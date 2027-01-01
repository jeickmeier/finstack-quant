//! Term loans and revolvers recompile their contractual schedule from their
//! own terms after a principal change settled outside the schedule.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowSchedule, CouponType, FloatingLegCompounding, FloatingRateSpec,
    LevelPaymentResetPolicy, OvernightIndexConstraintApplication, PrepaymentApplicationOrder,
    RateSpec,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_fixed_income::loan_terms::{
    LoanScheduleAdjustments, MarginStep, PrincipalPosting,
};
use finstack_quant_valuations_fixed_income::revolving_credit::{
    DrawRepayEvent, DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use finstack_quant_valuations_fixed_income::term_loan::TermLoan;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::macros::date;

fn sofr_rate(spread_bp: Decimal) -> FloatingRateSpec {
    FloatingRateSpec {
        index_id: "USD-SOFR".into(),
        forward_curve_id: Some("USD-SOFR".into()),
        spread_bp,
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: Some(OvernightIndexConstraintApplication::Daily),
        reset_lag_days: 0,
        fixing_calendar_id: Some("sofr".into()),
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        overnight_basis: Some(DayCount::Act360),
        index_day_count: None,
    }
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("finite amount")
}

fn posting(effective_date: Date, delta: f64) -> PrincipalPosting {
    PrincipalPosting {
        effective_date,
        delta: usd(delta),
    }
}

// Use the production money aggregator for dates with multiple accrual slices.
fn total(schedule: &CashFlowSchedule, kinds: &[CFKind], on: Date) -> f64 {
    let rows = schedule
        .get_flows()
        .iter()
        .filter(|flow| kinds.contains(&flow.get_kind()) && flow.get_date() == on)
        .map(|flow| flow.get_amount());
    usd(0.0)
        .checked_sum_exact(rows)
        .expect("USD settlements")
        .amount()
}

fn capitalized(schedule: &CashFlowSchedule, on: Date) -> f64 {
    let deltas = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Pik && flow.get_date() == on)
        .map(|flow| flow.get_principal_delta().expect("PIK principal"));
    usd(0.0)
        .checked_sum_exact(deltas)
        .expect("USD principal")
        .amount()
}

fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected:.10}, got {actual:.10}"
    );
}

/// A 10% loan of 100 on 30/360 with one semiannual coupon per half year.
fn semiannual_loan(coupon_type: CouponType) -> TermLoan {
    let mut loan = TermLoan::example().expect("term loan");
    loan.id = "LOAN".into();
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

/// The record's example: 10% on 100 for an exact quarter and on 60 for the
/// next exact quarter earns 2.50 and 1.50 inside one coupon.
#[test]
fn a_term_loan_coupon_accrues_on_the_dated_principal() {
    let loan = semiannual_loan(CouponType::Cash);
    let market = MarketContext::new();
    let rebuilt = loan
        .cashflow_schedule_with_adjustments(
            &market,
            date!(2025 - 01 - 01),
            &LoanScheduleAdjustments {
                postings: &[posting(date!(2025 - 04 - 01), -40.0)],
                ..Default::default()
            },
        )
        .expect("rebuilt schedule");

    assert_close(
        total(&rebuilt, &[CFKind::Fixed], date!(2025 - 07 - 01)),
        4.0,
    );
    // The second coupon earns on 60 throughout, and 60 is redeemed.
    assert_close(
        total(&rebuilt, &[CFKind::Fixed], date!(2026 - 01 - 01)),
        3.0,
    );
    assert_close(
        total(&rebuilt, &[CFKind::Notional], date!(2026 - 01 - 01)),
        60.0,
    );

    // The posting is a zero-cash principal row: its cash settled elsewhere.
    let row = rebuilt
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::PrePayment)
        .expect("posting row");
    assert_eq!(row.get_date(), date!(2025 - 04 - 01));
    assert_eq!(row.get_amount(), usd(0.0));
    assert_eq!(row.get_principal_delta(), Some(usd(-40.0)));

    // With no postings the loan's ordinary schedule is returned.
    let plain = loan
        .cashflow_schedule_with_adjustments(
            &market,
            date!(2025 - 01 - 01),
            &LoanScheduleAdjustments::default(),
        )
        .expect("plain schedule");
    let raw = loan
        .raw_cashflow_schedule(&market, loan.issue_date)
        .expect("raw schedule");
    assert_eq!(plain.get_flows(), raw.get_flows());
    assert_close(total(&plain, &[CFKind::Fixed], date!(2025 - 07 - 01)), 5.0);
}

/// The contractual 75% cash and 25% PIK split applies once to the rebuilt
/// coupon: 3 of cash and 1 capitalized, which the next coupon earns on.
#[test]
fn the_cash_pik_split_applies_once_to_the_rebuilt_coupon() {
    let loan = semiannual_loan(CouponType::split(dec!(0.75)).expect("cash share"));
    let rebuilt = loan
        .cashflow_schedule_with_adjustments(
            &MarketContext::new(),
            date!(2025 - 01 - 01),
            &LoanScheduleAdjustments {
                postings: &[posting(date!(2025 - 04 - 01), -40.0)],
                ..Default::default()
            },
        )
        .expect("rebuilt schedule");
    let july = date!(2025 - 07 - 01);
    assert_close(total(&rebuilt, &[CFKind::Fixed], july), 3.0);
    assert_close(capitalized(&rebuilt, july), 1.0);
    // 61 earns 10% for the second half year: 3.05 in total.
    let january = date!(2026 - 01 - 01);
    assert_close(total(&rebuilt, &[CFKind::Fixed], january), 2.2875);
    assert_close(capitalized(&rebuilt, january), 0.7625);
}

/// Later amortization and the maturity redemption are sized on what remains,
/// on an actual-day basis with the posting inside a coupon.
#[test]
fn later_term_loan_principal_is_sized_on_what_remains() {
    let mut loan = semiannual_loan(CouponType::Cash);
    loan.frequency = Tenor::quarterly();
    loan.day_count = DayCount::Act365F;
    loan.amortization = AmortizationSpec::PercentOfOriginalPerPeriod {
        fraction: rust_decimal::Decimal::new(3, 1),
    };
    let effective = date!(2025 - 02 - 15);
    let rebuilt = loan
        .cashflow_schedule_with_adjustments(
            &MarketContext::new(),
            date!(2025 - 01 - 01),
            &LoanScheduleAdjustments {
                postings: &[posting(effective, -50.0)],
                ..Default::default()
            },
        )
        .expect("rebuilt schedule");

    // 45 days on 100 and 45 days on 50 in the first quarter.
    assert_close(
        total(&rebuilt, &[CFKind::Fixed], date!(2025 - 04 - 01)),
        1.849_315_068_493_151,
    );
    // 30 is repaid on the first date, and only the 20 left on the second.
    assert_close(
        total(&rebuilt, &[CFKind::Amortization], date!(2025 - 04 - 01)),
        30.0,
    );
    assert_close(
        total(&rebuilt, &[CFKind::Amortization], date!(2025 - 07 - 01)),
        20.0,
    );
    let path = rebuilt.outstanding_by_date().expect("principal path");
    assert_close(path.last().expect("final balance").1.amount(), 0.0);
    assert!(path.iter().all(|(_, balance)| balance.amount() >= -1e-9));
}

#[test]
fn term_loan_accepts_linear_to_step_remaining_level_payment_and_prepayment_orders() {
    use finstack_quant_cashflows::builder::{LevelPaymentResetPolicy, PrepaymentApplicationOrder};
    let market = MarketContext::new();

    // 1. LinearTo with balloon on TermLoan
    let mut linear_to_loan = semiannual_loan(CouponType::Cash);
    linear_to_loan.frequency = Tenor::quarterly();
    linear_to_loan.amortization = AmortizationSpec::LinearTo {
        final_notional: usd(60.0),
    };
    linear_to_loan
        .validate()
        .expect("linear_to valid on TermLoan");
    let sched = linear_to_loan
        .raw_cashflow_schedule(&market, linear_to_loan.issue_date)
        .expect("linear_to schedule");
    assert_close(
        total(&sched, &[CFKind::Amortization], date!(2025 - 04 - 01)),
        10.0,
    );
    assert_close(
        total(&sched, &[CFKind::Notional], date!(2026 - 01 - 01)),
        60.0,
    );

    // 2. StepRemaining on TermLoan
    let mut step_loan = semiannual_loan(CouponType::Cash);
    step_loan.amortization = AmortizationSpec::StepRemaining {
        schedule: vec![(date!(2025 - 07 - 01), usd(75.0))],
    };
    step_loan
        .validate()
        .expect("step_remaining valid on TermLoan");
    let sched = step_loan
        .raw_cashflow_schedule(&market, step_loan.issue_date)
        .expect("step_remaining schedule");
    assert_close(
        total(&sched, &[CFKind::Amortization], date!(2025 - 07 - 01)),
        25.0,
    );
    assert_close(
        total(&sched, &[CFKind::Notional], date!(2026 - 01 - 01)),
        75.0,
    );

    // 3. LevelPayment on TermLoan (fully amortizing)
    let mut lp_loan = semiannual_loan(CouponType::Cash);
    lp_loan.amortization = AmortizationSpec::LevelPayment {
        start: None,
        end: None,
        final_notional: None,
        amortization_periods: None,
        reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
    };
    lp_loan.validate().expect("level_payment valid on TermLoan");
    let sched = lp_loan
        .raw_cashflow_schedule(&market, lp_loan.issue_date)
        .expect("level_payment schedule");
    // Independent two-period 5% annuity table on 100 USD, PMT 53.780487804878.
    for (date, interest, principal) in [
        (date!(2025 - 07 - 01), 5.0, 48.780_487_804_878),
        (date!(2026 - 01 - 01), 2.560_975_609_756, 51.219_512_195_122),
    ] {
        assert_close(total(&sched, &[CFKind::Fixed], date), interest);
        assert_close(total(&sched, &[CFKind::Amortization], date), principal);
    }
    assert_close(
        total(&sched, &[CFKind::Notional], date!(2026 - 01 - 01)),
        0.0,
    );

    // 4. ForwardOrder vs ProRata on TermLoan after posting
    let mut fwd_loan = linear_to_loan.clone();
    fwd_loan.prepayment_application_order = PrepaymentApplicationOrder::ForwardOrder;
    let fwd_sched = fwd_loan
        .cashflow_schedule_with_adjustments(
            &market,
            date!(2025 - 01 - 01),
            &LoanScheduleAdjustments {
                postings: &[posting(date!(2025 - 02 - 15), -25.0)],
                ..Default::default()
            },
        )
        .expect("forward order");
    // 25 credits Q1 (10 -> 0), Q2 (10 -> 0), Q3 (10 -> 5), Q4 stays 10, balloon stays 60
    assert_close(
        total(&fwd_sched, &[CFKind::Amortization], date!(2025 - 04 - 01)),
        0.0,
    );
    assert_close(
        total(&fwd_sched, &[CFKind::Amortization], date!(2025 - 07 - 01)),
        0.0,
    );
    assert_close(
        total(&fwd_sched, &[CFKind::Amortization], date!(2025 - 10 - 01)),
        5.0,
    );
    assert_close(
        total(&fwd_sched, &[CFKind::Amortization], date!(2026 - 01 - 01)),
        10.0,
    );
    assert_close(
        total(&fwd_sched, &[CFKind::Notional], date!(2026 - 01 - 01)),
        60.0,
    );

    let mut pr_loan = linear_to_loan;
    pr_loan.prepayment_application_order = PrepaymentApplicationOrder::ProRata;
    let pr_sched = pr_loan
        .cashflow_schedule_with_adjustments(
            &market,
            date!(2025 - 01 - 01),
            &LoanScheduleAdjustments {
                postings: &[posting(date!(2025 - 02 - 15), -25.0)],
                ..Default::default()
            },
        )
        .expect("pro rata");
    // Scale = 0.75: each quarter = 7.5, balloon = 45.0
    assert_close(
        total(&pr_sched, &[CFKind::Amortization], date!(2025 - 04 - 01)),
        7.5,
    );
    assert_close(
        total(&pr_sched, &[CFKind::Notional], date!(2026 - 01 - 01)),
        45.0,
    );
}

#[test]
fn a_term_loan_rejects_postings_it_cannot_apply() {
    let loan = semiannual_loan(CouponType::Cash);
    let market = MarketContext::new();
    let rebuild = |posting: PrincipalPosting| {
        loan.cashflow_schedule_with_adjustments(
            &market,
            date!(2025 - 01 - 01),
            &LoanScheduleAdjustments {
                postings: &[posting],
                ..Default::default()
            },
        )
        .expect_err("rejected posting")
        .to_string()
    };
    let error = rebuild(posting(date!(2025 - 04 - 01), -140.0));
    assert!(error.contains("exceeds"), "{error}");
    let error = rebuild(posting(date!(2025 - 01 - 01), -10.0));
    assert!(error.contains("outside the life"), "{error}");
    let error = rebuild(PrincipalPosting {
        effective_date: date!(2025 - 04 - 01),
        delta: Money::new(-10.0, Currency::EUR).expect("amount"),
    });
    assert!(error.contains("EUR"), "{error}");
}

/// On a loan that capitalizes interest, amortization after a posting is still
/// sized on what remains and the loan redeems to zero.
#[test]
fn a_capitalizing_loan_amortizes_what_remains_after_a_posting() {
    let mut loan =
        semiannual_loan(CouponType::split(rust_decimal::Decimal::new(5, 1)).expect("cash share"));
    loan.frequency = Tenor::quarterly();
    loan.amortization = AmortizationSpec::PercentOfOriginalPerPeriod {
        fraction: rust_decimal::Decimal::new(3, 1),
    };
    let rebuilt = loan
        .cashflow_schedule_with_adjustments(
            &MarketContext::new(),
            date!(2025 - 01 - 01),
            &LoanScheduleAdjustments {
                postings: &[posting(date!(2025 - 02 - 15), -50.0)],
                ..Default::default()
            },
        )
        .expect("rebuilt schedule");
    let path = rebuilt.outstanding_by_date().expect("principal path");
    assert_close(path.last().expect("final balance").1.amount(), 0.0);
    assert!(path.iter().all(|(_, balance)| balance.amount() >= -1e-9));
    // After the posting 50 is left. The first amortization pays its 30; the
    // second is sized on what is then outstanding, capitalized interest
    // included, so it pays more than the 20 of funded principal left and
    // nothing remains for a third.
    let second = total(&rebuilt, &[CFKind::Amortization], date!(2025 - 07 - 01));
    assert!(second > 20.0 && second < 30.0, "{second}");
    assert_close(
        total(&rebuilt, &[CFKind::Amortization], date!(2025 - 10 - 01)),
        0.0,
    );
}

/// A PIK loan's balance includes its capitalized interest: 100 at 10% is 105
/// after the first semi-annual coupon, so 105 repays it and 106 is refused.
#[test]
fn a_posting_may_repay_capitalized_interest() {
    let loan = semiannual_loan(CouponType::Pik);
    let market = MarketContext::new();
    let rebuild = |amount: f64| {
        loan.cashflow_schedule_with_adjustments(
            &market,
            date!(2025 - 01 - 01),
            &LoanScheduleAdjustments {
                postings: &[posting(date!(2025 - 10 - 01), -amount)],
                ..Default::default()
            },
        )
    };
    let repaid = rebuild(105.0).expect("the capitalized balance is repayable");
    let balances = repaid.outstanding_by_date().expect("balances");
    let on_posting = balances
        .iter()
        .rfind(|(on, _)| *on <= date!(2025 - 10 - 01))
        .expect("balance at the posting");
    assert_close(on_posting.1.amount(), 0.0);
    let error = rebuild(106.0)
        .expect_err("more than outstanding")
        .to_string();
    assert!(error.contains("negative"), "{error}");
}

/// A 200 commitment with 100 drawn at 8%, a 50 bp commitment fee on the
/// undrawn amount and a 25 bp usage fee on the drawn amount, on ACT/360.
fn revolver(events: Vec<DrawRepayEvent>) -> RevolvingCredit {
    let mut facility = RevolvingCredit::example().expect("revolver");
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
    facility
}

#[test]
fn external_capitalizations_are_zero_cash_balance_changes_on_both_loan_types() {
    use finstack_quant_valuations_fixed_income::revolving_credit::RevolverTermOutSpec;

    let market = MarketContext::new();
    let loan = semiannual_loan(CouponType::Cash);
    let mut facility = revolver(Vec::new());
    facility.term_out = Some(RevolverTermOutSpec {
        conversion_date: date!(2025 - 07 - 01),
        amortization: AmortizationSpec::None,
        term_out_fee_bp: dec!(0),
        term_out_margin_step_bp: dec!(0),
    });
    let postings = [
        posting(date!(2025 - 02 - 15), 5.0),
        posting(date!(2025 - 08 - 15), 7.0),
    ];
    let adjustments = LoanScheduleAdjustments {
        postings: &postings,
        ..Default::default()
    };
    for schedule in [
        loan.cashflow_schedule_with_adjustments(&market, loan.issue_date, &adjustments)
            .unwrap(),
        facility
            .cashflow_schedule_with_adjustments(&market, facility.issue_date, &adjustments)
            .unwrap(),
    ] {
        for event in postings {
            let row = schedule
                .get_flows()
                .iter()
                .find(|row| {
                    row.get_balance_date() == Some(event.effective_date)
                        && row.get_principal_delta() == Some(event.delta)
                })
                .expect("balance posting");
            assert_eq!(row.get_kind(), CFKind::Notional);
            assert_eq!(row.get_amount(), usd(0.0));
        }
        let redemption = schedule
            .get_flows()
            .iter()
            .find(|row| row.get_kind() == CFKind::Notional && row.get_amount().amount() > 0.0)
            .expect("redemption");
        assert_eq!(redemption.get_amount(), usd(112.0));
    }
}

fn quarter_rows(schedule: &CashFlowSchedule, on: Date) -> (f64, f64, f64) {
    (
        total(schedule, &[CFKind::Fixed], on),
        total(schedule, &[CFKind::CommitmentFee], on),
        total(schedule, &[CFKind::UsageFee], on),
    )
}

/// A swept revolver earns interest and usage fees on the lower drawn balance
/// and commitment fees on the higher undrawn amount, from the effective date.
#[test]
fn a_swept_revolver_rebuilds_interest_and_balance_fees() {
    let facility = revolver(Vec::new());
    let market = MarketContext::new();
    let as_of = facility.issue_date;
    let plain = facility
        .raw_cashflow_schedule(&market, as_of)
        .expect("plain schedule");
    let first = plain
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::Fixed)
        .expect("first coupon")
        .get_date();
    let (interest, commitment_fee, usage_fee) = quarter_rows(&plain, first);
    // 90 days from 1 January to 1 April.
    assert_close(interest, 2.0);
    assert_close(commitment_fee, 0.125);
    assert_close(usage_fee, 0.0625);

    // 40 swept at the close of 14 February: 45 days at 100, then 45 at 60.
    let rebuilt = facility
        .cashflow_schedule_with_adjustments(
            &market,
            as_of,
            &LoanScheduleAdjustments {
                postings: &[posting(date!(2025 - 02 - 15), -40.0)],
                ..Default::default()
            },
        )
        .expect("rebuilt schedule");
    let (interest, commitment_fee, usage_fee) = quarter_rows(&rebuilt, first);
    assert_close(interest, 1.6);
    assert_close(commitment_fee, 0.15);
    assert_close(usage_fee, 0.05);

    // The payment is a single original cash coupon. The payoff owner
    // separately retains the 45 days earned before the principal change.
    let mut coupons = rebuilt.coupons().filter(|flow| flow.get_date() == first);
    let coupon = coupons.next().expect("quarterly coupon");
    assert!(coupons.next().is_none());
    let period = coupon.get_accrual().as_ref().expect("original period");
    assert_eq!(
        (period.get_start(), period.get_end()),
        (as_of, date!(2025 - 04 - 01))
    );
    assert_close(coupon.get_amount().amount(), 1.6);
    let earned_at_posting =
        finstack_quant_valuations_core::instruments::Instrument::earned_cash_interest(
            &facility,
            &rebuilt,
            date!(2025 - 02 - 15),
        )
        .expect("earned cash before the sweep");
    assert_close(earned_at_posting.amount(), 1.0);
    let cutoff = date!(2025 - 03 - 02);
    let quoted = finstack_quant_cashflows::accrual::accrued_interest(
        &rebuilt,
        cutoff,
        finstack_quant_core::currency::Currency::USD,
        &[],
    )
    .expect("cash quote");
    // The quote prorates the coupon over 60 of 90 days. Earned cash
    // includes the first 45 days and only 15 of the reduced balance.
    assert_close(quoted.amount(), 1.066_666_666_666_667);
    let earned = finstack_quant_valuations_core::instruments::Instrument::earned_cash_interest(
        &facility, &rebuilt, cutoff,
    )
    .expect("earned cash after sweep");
    assert_close(earned.amount(), 1.2);

    // The posting is a zero-cash principal row and 60 is repaid at maturity.
    let row = rebuilt
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::PrePayment)
        .expect("posting row");
    assert_eq!(row.get_amount(), usd(0.0));
    assert_eq!(row.get_principal_delta(), Some(usd(-40.0)));
    // USNY rolls New Year's Day to the next business day.
    assert_close(
        total(&rebuilt, &[CFKind::Notional], date!(2026 - 01 - 02)),
        60.0,
    );
}

/// The facility's terms survive a zero balance: a contractual redraw after a
/// full sweep earns the facility's rate again.
#[test]
fn a_revolver_keeps_its_terms_through_a_zero_balance_and_a_redraw() {
    let facility = revolver(vec![DrawRepayEvent {
        date: date!(2025 - 07 - 01),
        amount: usd(80.0),
        is_draw: true,
    }]);
    let market = MarketContext::new();
    let rebuilt = facility
        .cashflow_schedule_with_adjustments(
            &market,
            facility.issue_date,
            &LoanScheduleAdjustments {
                postings: &[posting(date!(2025 - 04 - 01), -100.0)],
                ..Default::default()
            },
        )
        .expect("rebuilt schedule");
    let coupons: Vec<(Date, f64)> = rebuilt
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Fixed)
        .map(|flow| (flow.get_date(), flow.get_amount().amount()))
        .collect();
    // Nothing is drawn in the second quarter, so it pays no interest; the
    // third quarter (92 days) earns 8% on the 80 redrawn.
    assert_eq!(coupons.len(), 3, "{coupons:?}");
    // ACT/360 on 100 for 90 days, then on 80 for each 92-day quarter.
    assert_close(coupons[0].1, 2.0);
    assert_close(coupons[1].1, 1.635_555_555_555_556);
    assert_close(coupons[2].1, 1.635_555_555_555_556);
}

/// A scheduled repayment after a sweep repays what is left: 100 drawn, 70
/// swept, and the facility's own repayment of 50 pays the remaining 30.
#[test]
fn a_revolver_repayment_after_a_posting_repays_what_is_left() {
    let facility = revolver(vec![DrawRepayEvent {
        date: date!(2025 - 08 - 15),
        amount: usd(50.0),
        is_draw: false,
    }]);
    let market = MarketContext::new();
    let as_of = date!(2025 - 01 - 01);
    let rebuilt = facility
        .cashflow_schedule_with_adjustments(
            &market,
            as_of,
            &LoanScheduleAdjustments {
                postings: &[posting(date!(2025 - 05 - 15), -70.0)],
                ..Default::default()
            },
        )
        .expect("the repayment is capped, not refused");
    assert_close(
        total(&rebuilt, &[CFKind::Notional], date!(2025 - 08 - 15)),
        30.0,
    );
    let path = rebuilt.outstanding_by_date().expect("principal path");
    assert!(path.iter().all(|(_, balance)| balance.amount() >= -1e-9));
}

#[test]
fn a_revolver_rejects_postings_it_cannot_apply() {
    let facility = revolver(Vec::new());
    let market = MarketContext::new();
    let rebuild = |as_of: Date, posting: PrincipalPosting| {
        facility
            .cashflow_schedule_with_adjustments(
                &market,
                as_of,
                &LoanScheduleAdjustments {
                    postings: &[posting],
                    ..Default::default()
                },
            )
            .expect_err("rejected posting")
            .to_string()
    };
    let issue = facility.issue_date;
    // More than is drawn, and a capitalization above the commitment.
    let error = rebuild(issue, posting(date!(2025 - 04 - 01), -140.0));
    assert!(error.contains("exceeds current balance"), "{error}");
    let error = rebuild(issue, posting(date!(2025 - 04 - 01), 140.0));
    assert!(error.contains("exceed commitment"), "{error}");
    // `drawn` is the balance at the anchor, so an earlier posting cannot be
    // replayed on top of it.
    let error = rebuild(date!(2025 - 05 - 01), posting(date!(2025 - 04 - 01), -40.0));
    assert!(
        error.contains("on or before the simulation anchor"),
        "{error}"
    );
    let error = rebuild(
        issue,
        PrincipalPosting {
            effective_date: date!(2025 - 04 - 01),
            delta: Money::new(-10.0, Currency::EUR).expect("amount"),
        },
    );
    assert!(error.contains("EUR"), "{error}");
}

/// The record's example: a 10 coupon with a 40% PIK election pays 6 in cash
/// and capitalizes 4 once, on the coupon date; earlier coupons are unchanged.
#[test]
fn a_dated_coupon_election_splits_the_coupons_it_covers() {
    use finstack_quant_valuations_fixed_income::loan_terms::CouponElection;
    let mut loan = semiannual_loan(CouponType::Cash);
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(20, 2),
    };
    let market = MarketContext::new();
    assert_eq!(
        loan.coupon_period_starts().expect("coupon grid"),
        vec![date!(2025 - 01 - 01), date!(2025 - 07 - 01)]
    );
    let split = CouponType::split(dec!(0.6)).expect("cash share");
    let rebuilt = loan
        .cashflow_schedule_with_adjustments(
            &market,
            date!(2025 - 01 - 01),
            &LoanScheduleAdjustments {
                elections: &[CouponElection {
                    effective_date: date!(2025 - 07 - 01),
                    coupon_type: split,
                    pik_margin_step_bp: dec!(0),
                }],
                ..Default::default()
            },
        )
        .expect("elected schedule");
    let july = date!(2025 - 07 - 01);
    let january = date!(2026 - 01 - 01);
    assert_close(total(&rebuilt, &[CFKind::Fixed], july), 10.0);
    assert_close(capitalized(&rebuilt, july), 0.0);
    assert_close(total(&rebuilt, &[CFKind::Fixed], january), 6.0);
    assert_close(capitalized(&rebuilt, january), 4.0);
    assert_close(total(&rebuilt, &[CFKind::Notional], january), 104.0);

    // An election takes effect only at the start of a coupon period.
    let error = loan
        .cashflow_schedule_with_adjustments(
            &market,
            date!(2025 - 01 - 01),
            &LoanScheduleAdjustments {
                elections: &[CouponElection {
                    effective_date: date!(2025 - 05 - 15),
                    coupon_type: split,
                    pik_margin_step_bp: dec!(0),
                }],
                ..Default::default()
            },
        )
        .expect_err("off-cycle election")
        .to_string();
    assert!(error.contains("does not start a coupon period"), "{error}");
}

#[test]
fn a_scheduled_sofr_revolver_earns_only_observations_through_the_reporting_date() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_valuations_core::instruments::Instrument;
    let mut facility = revolver(vec![]);
    facility.issue_date = date!(2025 - 03 - 03);
    facility.maturity = date!(2025 - 03 - 31);
    facility.commitment = usd(100_000_000.0);
    facility.drawn = facility.commitment;
    facility.calendar_id = Some("weekends_only".into());
    facility.business_day_convention = BusinessDayConvention::Unadjusted;
    let spec = sofr_rate(0.into());

    facility.frequency = Tenor::monthly();
    facility.rate = RateSpec::Floating(spec);
    let cutoff = date!(2025 - 03 - 17);
    let history = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        (0..14)
            .map(|n| (facility.issue_date + time::Duration::days(n), 0.02))
            .collect(),
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("historical SOFR");
    for future in [0.06, 0.14] {
        let forward =
            ForwardCurve::flat("USD-SOFR", cutoff, future, DayCount::Act360).expect("forward");
        let market = MarketContext::new()
            .insert(forward)
            .expect("market")
            .insert_series(history.clone())
            .with_published_fixings(cutoff, vec!["USD-SOFR".into()])
            .expect("publication");
        let schedule = facility
            .raw_cashflow_schedule(&market, cutoff)
            .expect("facility schedule");
        let earned = facility
            .earned_cash_interest(&schedule, cutoff)
            .expect("earned cash");
        assert!(
            (earned.amount() - 77_804.02).abs() < 0.005,
            "earned {earned} at {future}"
        );
    }
}

/// Saturday March 15 and the two days after it each count back two business days
/// to Thursday the 13th, so the 3% of Wednesday March 12 is earned with the
/// first weekend day and nothing is added until Tuesday.
#[test]
fn a_shifted_sofr_revolver_earns_each_fixing_with_its_first_day() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_valuations_core::instruments::Instrument;
    let mut facility = revolver(vec![]);
    facility.issue_date = date!(2025 - 03 - 03);
    facility.maturity = date!(2025 - 03 - 31);
    facility.commitment = usd(100_000_000.0);
    facility.drawn = facility.commitment;
    facility.calendar_id = Some("weekends_only".into());
    facility.business_day_convention = BusinessDayConvention::Unadjusted;
    facility.frequency = Tenor::monthly();
    let mut spec = sofr_rate(0.into());

    spec.compounding = FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 };
    spec.overnight_index_constraints = Some(OvernightIndexConstraintApplication::Daily);
    facility.rate = RateSpec::Floating(spec);
    // SOFR is 2%, except 3% on March 12.
    let first = date!(2025 - 02 - 27);
    let history = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        (0..14)
            .map(|n| {
                (
                    first + time::Duration::days(n),
                    if n == 13 { 0.03 } else { 0.02 },
                )
            })
            .chain([(date!(2025 - 03 - 13), 0.02), (date!(2025 - 03 - 14), 0.02)])
            .collect(),
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("historical SOFR");
    let reporting = date!(2025 - 03 - 17);
    let market = MarketContext::new()
        .insert(ForwardCurve::flat("USD-SOFR", reporting, 0.02, DayCount::Act360).expect("curve"))
        .expect("market")
        .insert_series(history)
        .with_published_fixings(reporting, vec!["USD-SOFR".into()])
        .expect("publication");
    let schedule = facility
        .raw_cashflow_schedule(&market, reporting)
        .expect("facility schedule");
    for (cutoff, expected) in [
        (date!(2025 - 03 - 14), 72_244.448_285_735_81),
        (date!(2025 - 03 - 15), 80_583.801_989_759_62),
        (date!(2025 - 03 - 16), 80_583.801_989_759_62),
        (date!(2025 - 03 - 17), 80_583.801_989_759_62),
    ] {
        let earned = facility
            .earned_cash_interest(&schedule, cutoff)
            .expect("earned cash");
        assert!(
            (earned.amount() - expected).abs() < 1e-6,
            "earned {earned} through {cutoff}"
        );
    }
}

/// 10m is drawn from March 1, 2027 and 20m more from Good Friday, when SOFR is
/// closed, to the Monday. Thursday's fixing covers all three days of the larger
/// balance.
#[test]
fn a_sofr_revolver_drawn_over_a_closure_earns_the_index_on_every_day() {
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_valuations_core::instruments::Instrument;
    let event = |date, is_draw| DrawRepayEvent {
        date,
        amount: usd(20_000_000.0),
        is_draw,
    };
    let mut facility = revolver(vec![
        event(date!(2027 - 03 - 26), true),
        event(date!(2027 - 03 - 29), false),
    ]);
    facility.issue_date = date!(2027 - 03 - 01);
    facility.maturity = date!(2027 - 04 - 01);
    facility.commitment = usd(50_000_000.0);
    facility.drawn = usd(10_000_000.0);
    facility.frequency = Tenor::monthly();
    let spec = sofr_rate(0.into());

    facility.rate = RateSpec::Floating(spec);
    let as_of = facility.issue_date;
    let market = MarketContext::new()
        .insert(ForwardCurve::flat("USD-SOFR", as_of, 0.04, DayCount::Act360).expect("forward"))
        .expect("market");
    let schedule = facility
        .raw_cashflow_schedule(&market, as_of)
        .expect("facility schedule");
    // Offline 50-digit Decimal full-parent SOFR compounding (Rec 10 §5) on the
    // SOFR calendar at 4% continuous ACT/360 with Good Friday (2027-03-26) closure.
    let interest = total(&schedule, &[CFKind::Floating], facility.maturity);
    assert!(
        (interest - 41_189.787_426_765_3).abs() < 0.01,
        "coupon {interest}"
    );
    for (cutoff, expected) in [
        (date!(2027 - 03 - 26), 27_816.579_486_025_2),
        (date!(2027 - 03 - 28), 34_502.533_312_718_0),
        (date!(2027 - 03 - 29), 37_845.510_226_064_4),
        (date!(2027 - 03 - 30), 38_960.145_433_140_1),
    ] {
        let earned = facility
            .earned_cash_interest(&schedule, cutoff)
            .expect("earned cash");
        assert!(
            (earned.amount() - expected).abs() < 0.01,
            "earned {earned} through {cutoff}"
        );
    }
}

#[test]
fn a_scheduled_revolver_earns_interest_on_its_actual_drawn_path() {
    use finstack_quant_valuations_core::instruments::Instrument;
    let facility = revolver(vec![DrawRepayEvent {
        date: date!(2025 - 02 - 15),
        amount: usd(40.0),
        is_draw: false,
    }]);
    let schedule = facility
        .raw_cashflow_schedule(&MarketContext::new(), facility.issue_date)
        .expect("facility schedule");
    let earned = facility
        .earned_cash_interest(&schedule, date!(2025 - 03 - 02))
        .expect("earned cash");
    assert_close(earned.amount(), 1.2);
}

#[test]
fn fitted_bank_discounts_commitment_segment_funding_and_lagged_repayment() {
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_valuations_fixed_income::loan_terms::CommitmentStep;
    use finstack_quant_valuations_fixed_income::revolving_credit::{
        CreditSpreadProcessSpec, InterestRateProcessSpec, McConfig, StochasticUtilizationSpec,
        UtilizationProcess,
    };

    let mut facility = RevolvingCredit::example().unwrap();
    let as_of = date!(2023 - 12 - 20);
    facility.maturity = date!(2024 - 04 - 01);
    facility.payment_lag_days = 5;
    facility.commitment_steps.push(CommitmentStep {
        date: date!(2024 - 01 - 19),
        amount: facility.commitment.checked_mul_f64(0.8).unwrap(),
        reduction_fee_bp: Default::default(),
    });
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F).unwrap())
        .unwrap()
        .insert(ForwardCurve::flat("USD-SOFR-3M", as_of, 0.04, DayCount::Act360).unwrap())
        .unwrap();
    let config = McConfig {
        credit_spread_process: CreditSpreadProcessSpec::Constant(0.0),
        interest_rate_process: Some(InterestRateProcessSpec::HullWhite1F {
            hw1f_mean_reversion: 0.1,
            hw1f_sigma: 0.01,
        }),
        correlation_matrix: None,
        util_credit_corr: None,
    };
    let stochastic = StochasticUtilizationSpec {
        utilization_process: UtilizationProcess::MeanReverting {
            theta: 0.5,
            kappa: 1.0,
            sigma: 0.1,
            spread_sensitivity: 0.0,
        },
        mc_config: Some(config),
    };
    facility.draw_repay_spec = DrawRepaySpec::Stochastic(Box::new(stochastic));
    facility.instrument_pricing_overrides.model_config.mc_paths = Some(2);
    facility
        .instrument_pricing_overrides
        .model_config
        .mc_antithetic = Some(false);
    facility
        .instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("base".into());
    let (_, result) = crate::revolving_credit::captured(&facility, &market, as_of);
    assert!(!result.paths.is_empty());
    for path in result.paths {
        let flows = path.schedule.as_ref().expect("path schedule").get_flows();
        let bank = path.bank_discounts.as_ref().expect("discounts");
        // Under Rec 10 §8 right-endpoint funding on the Rec 11 §3 weekly refined
        // grid, funding posts at right endpoints including the Jan 19 commitment
        // step, and terminal cash settles after maturity (payment_lag_days = 5).
        assert!(
            flows
                .iter()
                .any(|flow| flow.get_date() == date!(2024 - 01 - 19)
                    && matches!(flow.get_kind(), CFKind::Notional | CFKind::PrePayment))
        );
        assert!(
            flows
                .iter()
                .any(|flow| flow.get_date() > date!(2024 - 01 - 19)
                    && flow.get_date() <= facility.maturity
                    && flow.get_kind() == CFKind::Notional)
        );
        assert!(
            flows
                .iter()
                .any(|flow| flow.get_date() > facility.maturity
                    && flow.get_kind() == CFKind::Notional)
        );
        for flow in flows {
            let i = bank
                .binary_search_by_key(&flow.get_date(), |point| point.0)
                .expect("cashflow settlement has a simulated discount");
            assert!(bank[i].1.is_finite() && bank[i].1 > 0.0);
        }
    }
}

#[test]
fn a_term_revolver_uses_the_benchmark_publication_calendar_at_reset_and_reporting() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_fixed_income::revolving_credit::cashflow_engine::{
        CashflowEngine, ThreeFactorPathData,
    };
    let mut facility = revolver(vec![]);
    facility.issue_date = date!(2025 - 11 - 27); // Thanksgiving.
    facility.maturity = date!(2026 - 02 - 27);
    facility.calendar_id = Some("weekends_only".into());
    facility.business_day_convention = BusinessDayConvention::ModifiedFollowing;
    facility.rate = RateSpec::Floating(FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: Some("USD-SOFR-3M".into()),
        reset_lag_days: 0,
        fixing_calendar_id: Some("weekends_only".into()),
        compounding: FloatingLegCompounding::Simple,
        overnight_basis: None,
        overnight_index_constraints: None,
        ..sofr_rate(0.into())
    });
    let observed = date!(2025 - 11 - 28);
    let as_of = date!(2025 - 12 - 01);
    let series = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(date!(2025 - 11 - 26), 0.12), (observed, 0.04)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("published term rates");
    let market = MarketContext::new()
        .insert(ForwardCurve::flat("USD-SOFR-3M", as_of, 0.10, DayCount::Act360).expect("forward"))
        .expect("market")
        .insert(
            DiscountCurve::flat(
                facility.discount_curve_id.as_str(),
                as_of,
                0.03,
                DayCount::Act365F,
            )
            .expect("discount curve"),
        )
        .expect("discount market")
        .insert_series(series);
    let schedule = facility
        .raw_cashflow_schedule(&market, as_of)
        .expect("term fixing from Friday");
    let coupon = schedule.coupons().next().expect("coupon");
    assert_eq!(coupon.get_reset_date(), Some(observed));
    // ACT/360 on USD 100 at 4% for the full 92 days and four earned days.
    assert_close(coupon.get_amount().amount(), 1.022_222_222_222_222);
    assert_close(
        facility
            .earned_cash_interest(&schedule, as_of)
            .expect("earned")
            .amount(),
        0.044_444_444_444_444,
    );
    let index_history = market.get_series("FIXING:USD-SOFR-3M").expect("series");
    let path = CashflowEngine::new(&facility, Some(&market), as_of, Some(index_history))
        .expect("path engine")
        .generate_stochastic_path(ThreeFactorPathData {
            payment_dates: vec![facility.issue_date, facility.maturity],
            time_points: vec![0.0, 0.252_054_794_520_548],
            utilization_path: vec![0.5; 2],
            short_rate_path: vec![0.20; 2],
            credit_spread_path: vec![0.0; 2],
            bank_discounts: Some(vec![(as_of, 1.0)]),
        })
        .expect("path uses the published fixing");
    let path_coupon = path.schedule.coupons().next().expect("path coupon");
    assert_eq!(path_coupon.get_reset_date(), Some(observed));
    assert_close(
        path_coupon.get_amount().amount(),
        coupon.get_amount().amount(),
    );
}

#[test]
fn loan_schedule_adjustments_apply_margin_step_cure_pik_premium_draw_stop_and_acceleration() {
    use finstack_quant_valuations_fixed_income::loan_terms::{CouponElection, LetterOfCreditSpec};

    let mut loan = semiannual_loan(CouponType::Cash);
    loan.maturity = date!(2027 - 01 - 01);
    loan.frequency = Tenor::semi_annual();
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(10, 2),
    };
    let market = MarketContext::new();

    // 1. +200 bp penalty on 2025-07-01, cured (-200 bp) on 2026-01-01,
    //    plus +100 bp PIK margin step-up on 2026-01-01 reverting on 2026-07-01.
    let sched = loan
        .cashflow_schedule_with_adjustments(
            &market,
            date!(2025 - 01 - 01),
            &LoanScheduleAdjustments {
                margin_steps: &[
                    MarginStep {
                        date: date!(2025 - 07 - 01),
                        delta_bp: dec!(200),
                    },
                    MarginStep {
                        date: date!(2026 - 01 - 01),
                        delta_bp: dec!(-200),
                    },
                ],
                elections: &[
                    CouponElection {
                        effective_date: date!(2026 - 01 - 01),
                        coupon_type: CouponType::Pik,
                        pik_margin_step_bp: dec!(100),
                    },
                    CouponElection {
                        effective_date: date!(2026 - 07 - 01),
                        coupon_type: CouponType::Cash,
                        pik_margin_step_bp: dec!(0),
                    },
                ],
                ..Default::default()
            },
        )
        .expect("dynamic margin + pik premium schedule");

    // H1 2025: 10% on 100 -> 5.0 cash
    assert_close(total(&sched, &[CFKind::Fixed], date!(2025 - 07 - 01)), 5.0);
    // H2 2025: 12% (+200 bp) on 100 -> 6.0 cash
    assert_close(total(&sched, &[CFKind::Fixed], date!(2026 - 01 - 01)), 6.0);
    // H1 2026: cured (-200 bp) + PIK (+100 bp) = 11% PIK on 100 -> 5.5 capitalized
    assert_close(capitalized(&sched, date!(2026 - 07 - 01)), 5.5);
    // H2 2026: reverted to cash (10%) on 105.5 -> 5.275 cash, 105.5 redemption
    assert_close(
        total(&sched, &[CFKind::Fixed], date!(2027 - 01 - 01)),
        5.275,
    );
    assert_close(
        total(&sched, &[CFKind::Notional], date!(2027 - 01 - 01)),
        105.5,
    );

    // 2. Accelerated maturity truncates schedule and redeems early.
    let accel = loan
        .cashflow_schedule_with_adjustments(
            &market,
            date!(2025 - 01 - 01),
            &LoanScheduleAdjustments {
                accelerated_maturity: Some(date!(2026 - 01 - 01)),
                ..Default::default()
            },
        )
        .expect("accelerated term loan");
    assert!(
        accel
            .get_flows()
            .iter()
            .all(|f| f.get_date() <= date!(2026 - 01 - 01))
    );
    assert_close(
        total(&accel, &[CFKind::Notional], date!(2026 - 01 - 01)),
        100.0,
    );

    // 3. Revolver draw_stop, dynamic margin step, accelerated maturity, and LC draw cap check.
    let mut rcf = revolver(vec![DrawRepayEvent {
        date: date!(2025 - 07 - 01),
        amount: usd(50.0),
        is_draw: true,
    }]);
    let stopped = rcf
        .cashflow_schedule_with_adjustments(
            &market,
            rcf.issue_date,
            &LoanScheduleAdjustments {
                draw_stop: Some(date!(2025 - 06 - 01)),
                margin_steps: &[MarginStep {
                    date: date!(2025 - 04 - 01),
                    delta_bp: dec!(200),
                }],
                accelerated_maturity: Some(date!(2025 - 10 - 01)),
                ..Default::default()
            },
        )
        .expect("adjusted revolver");
    assert!(
        stopped
            .get_flows()
            .iter()
            .all(|f| f.get_date() <= date!(2025 - 10 - 01))
    );
    // Draw on 2025-07-01 was blocked by draw_stop, so terminal redemption stays 100.0.
    assert_close(
        total(&stopped, &[CFKind::Notional], date!(2025 - 10 - 01)),
        100.0,
    );
    // Q2 interest (91 days ACT/360) accrues at 8% + 200 bp = 10% on 100.
    assert_close(
        total(&stopped, &[CFKind::Fixed], date!(2025 - 07 - 01)),
        2.527_777_777_777_778,
    );

    // LC capacity check: commitment 200, drawn 100, LC 70 -> remaining capacity is 30, so drawing 50 fails.
    rcf.lc = Some(LetterOfCreditSpec {
        sublimit: usd(100.0),
        outstanding: usd(70.0),
        fee_bp: Some(150.0),
        fronting_fee_bp: 12.5,
        leq: 0.5,
        events: Vec::new(),
    });
    let err = rcf
        .raw_cashflow_schedule(&market, rcf.issue_date)
        .expect_err("draw + LC > commitment must fail")
        .to_string();
    assert!(err.contains("exceed commitment"), "{err}");
}

#[test]
fn converted_revolver_keeps_monthly_term_fixings_in_quarterly_coupons() {
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_valuations_fixed_income::revolving_credit::RevolverTermOutSpec;

    let issue = date!(2025 - 01 - 02);
    let conversion = date!(2025 - 04 - 02);
    let mut facility = revolver(vec![]);
    facility.issue_date = issue;
    facility.reset_frequency = Some(Tenor::monthly());
    facility.maturity = date!(2025 - 07 - 02);
    facility.business_day_convention = BusinessDayConvention::ModifiedFollowing;
    facility.rate = RateSpec::Floating(FloatingRateSpec {
        index_id: "USD-SOFR-1M".into(),
        forward_curve_id: Some("USD-SOFR-1M".into()),
        reset_lag_days: 0,
        compounding: FloatingLegCompounding::Simple,
        overnight_basis: None,
        overnight_index_constraints: None,
        ..sofr_rate(dec!(0))
    });
    facility.term_out = Some(RevolverTermOutSpec {
        conversion_date: conversion,
        amortization: AmortizationSpec::None,
        term_out_fee_bp: dec!(0),
        term_out_margin_step_bp: dec!(0),
    });
    let curve = ForwardCurve::flat("USD-SOFR-1M", issue, 0.04, DayCount::Act360).unwrap();
    let market = MarketContext::new().insert(curve).unwrap();
    let schedule = facility.raw_cashflow_schedule(&market, issue).unwrap();
    let resets: Vec<_> = schedule
        .get_meta()
        .projected_fixings
        .iter()
        .filter(|fixing| fixing.index_id() == "USD-SOFR-1M" && fixing.date() >= conversion)
        .map(|fixing| fixing.date())
        .collect();
    assert_eq!(
        resets,
        [conversion, date!(2025 - 05 - 02), date!(2025 - 06 - 02)]
    );
    assert_eq!(
        schedule.outstanding_by_date().unwrap().last().unwrap().1,
        usd(0.0)
    );
}

/// A margin step after conversion reprices whole coupons from its date and
/// leaves every month-end coupon date in place.
#[test]
fn converted_revolver_margin_step_moves_no_coupon_date() {
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_valuations_fixed_income::revolving_credit::RevolverTermOutSpec;

    let issue = date!(2024 - 12 - 31);
    let conversion = date!(2025 - 06 - 30);
    let mut facility = revolver(vec![]);
    facility.issue_date = issue;
    facility.maturity = date!(2026 - 12 - 31);
    facility.drawn = usd(50.0);
    facility.frequency = Tenor::quarterly();
    facility.day_count = DayCount::Act360;
    facility.term_out = Some(RevolverTermOutSpec {
        conversion_date: conversion,
        amortization: AmortizationSpec::None,
        term_out_fee_bp: dec!(0),
        term_out_margin_step_bp: dec!(0),
    });
    let curve = ForwardCurve::flat("USD-SOFR-3M", issue, 0.04, DayCount::Act360).unwrap();
    let market = MarketContext::new().insert(curve).unwrap();
    let floating = RateSpec::Floating(FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: Some("USD-SOFR-3M".into()),
        reset_lag_days: 0,
        compounding: FloatingLegCompounding::Simple,
        overnight_basis: None,
        overnight_index_constraints: None,
        ..sofr_rate(dec!(0))
    });
    let coupons = |facility: &RevolvingCredit| -> Vec<(Date, f64)> {
        facility
            .raw_cashflow_schedule(&market, issue)
            .unwrap()
            .get_flows()
            .iter()
            .filter(|flow| {
                matches!(flow.get_kind(), CFKind::Floating | CFKind::Fixed)
                    && flow.get_date() > conversion
            })
            .map(|flow| (flow.get_date(), flow.get_rate().unwrap()))
            .collect()
    };
    for rate in [
        floating,
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(4, 2),
        },
    ] {
        facility.rate = rate;
        facility.margin_steps.clear();
        let level = coupons(&facility);
        facility.margin_steps = vec![MarginStep {
            date: date!(2026 - 06 - 30),
            delta_bp: dec!(25),
        }];
        let stepped = coupons(&facility);
        for ((date, rate), ((level_date, level_rate), (expected_date, margin))) in
            stepped.iter().zip(level.iter().zip([
                (date!(2025 - 09 - 30), 0.0),
                (date!(2025 - 12 - 31), 0.0),
                (date!(2026 - 03 - 31), 0.0),
                (date!(2026 - 06 - 30), 0.0),
                (date!(2026 - 09 - 30), 0.0025),
                (date!(2026 - 12 - 31), 0.0025),
            ]))
        {
            assert_eq!([*date, *level_date], [expected_date; 2]);
            assert!((rate - level_rate - margin).abs() < 1e-15, "{date}: {rate}");
        }
        assert_eq!([stepped.len(), level.len()], [6; 2]);
    }
}

/// A loan of 100 over four half years repays 25 each half year under every plan
/// below. Ended early, it still repays 25 on 1 July 2025 and the other 75 on the
/// end date, whether that is a coupon date or not.
#[test]
fn an_early_end_keeps_the_instalments_before_it() {
    let dates = [
        date!(2025 - 07 - 01),
        date!(2026 - 01 - 01),
        date!(2026 - 07 - 01),
        date!(2027 - 01 - 01),
    ];
    let quarter_each = || dates.map(|date| (date, usd(25.0))).to_vec();
    let plans = [
        AmortizationSpec::LinearTo {
            final_notional: usd(0.0),
        },
        AmortizationSpec::StepRemaining {
            schedule: dates
                .into_iter()
                .zip([75.0, 50.0, 25.0, 0.0].map(usd))
                .collect(),
        },
        AmortizationSpec::LinearBetween {
            start: date!(2025 - 01 - 01),
            end: date!(2027 - 01 - 01),
        },
        AmortizationSpec::CustomPrincipal {
            items: quarter_each(),
        },
        AmortizationSpec::Sculpted {
            items: quarter_each(),
        },
        AmortizationSpec::WeightedSchedule {
            start: None,
            end: None,
            weights: vec![1.0; 4],
            final_notional: None,
        },
    ];
    for plan in plans {
        let mut loan = semiannual_loan(CouponType::Cash);
        loan.maturity = date!(2027 - 01 - 01);
        loan.stub = StubKind::ShortBack;
        loan.amortization = plan.clone();
        for end in [date!(2025 - 10 - 01), date!(2026 - 01 - 01)] {
            let ended = loan
                .cashflow_schedule_with_adjustments(
                    &MarketContext::new(),
                    loan.issue_date,
                    &LoanScheduleAdjustments {
                        accelerated_maturity: Some(end),
                        ..Default::default()
                    },
                )
                .unwrap_or_else(|error| panic!("{plan:?} ended on {end}: {error}"));
            let repaid = |on| total(&ended, &[CFKind::Amortization, CFKind::Notional], on);
            assert_close(repaid(dates[0]), 25.0);
            assert_close(repaid(end), 75.0);
        }
    }
}

/// A prepayment of 20 on 1 April 2025 changes the next instalment by the loan's own
/// application order. Ending the loan later must not apply it twice.
#[test]
fn an_early_end_does_not_apply_a_prepayment_twice() {
    for order in [
        PrepaymentApplicationOrder::ForwardOrder,
        PrepaymentApplicationOrder::InverseOrder,
        PrepaymentApplicationOrder::ProRata,
    ] {
        let mut loan = semiannual_loan(CouponType::Cash);
        loan.maturity = date!(2027 - 01 - 01);
        loan.stub = StubKind::ShortBack;
        loan.amortization = AmortizationSpec::LinearTo {
            final_notional: usd(0.0),
        };
        loan.prepayment_application_order = order;
        let repaid = |accelerated_maturity| {
            let schedule = loan
                .cashflow_schedule_with_adjustments(
                    &MarketContext::new(),
                    loan.issue_date,
                    &LoanScheduleAdjustments {
                        postings: &[posting(date!(2025 - 04 - 01), -20.0)],
                        accelerated_maturity,
                        ..Default::default()
                    },
                )
                .expect("schedule");
            [date!(2025 - 07 - 01), date!(2026 - 01 - 01)]
                .map(|on| total(&schedule, &[CFKind::Amortization], on))
        };
        assert_eq!(
            repaid(Some(date!(2026 - 04 - 01))),
            repaid(None),
            "{order:?}"
        );
    }
}

/// The interest dates and amounts before an early end are the contractual ones,
/// whichever end the odd period is at. The last period runs from the last coupon to
/// 1 April 2026: 100 at 10% for 90 days on 30/360.
#[test]
fn an_early_end_does_not_move_the_coupons_before_it() {
    let end = date!(2026 - 04 - 01);
    for (issue, stub, first) in [
        // 136 days from 15 February to 1 July.
        (date!(2025 - 02 - 15), StubKind::ShortFront, 34.0 / 9.0),
        (date!(2025 - 01 - 01), StubKind::None, 5.0),
        (date!(2025 - 01 - 01), StubKind::ShortBack, 5.0),
    ] {
        let mut loan = semiannual_loan(CouponType::Cash);
        loan.issue_date = issue;
        loan.maturity = date!(2027 - 01 - 01);
        loan.stub = stub;
        let ended = loan
            .cashflow_schedule_with_adjustments(
                &MarketContext::new(),
                issue,
                &LoanScheduleAdjustments {
                    accelerated_maturity: Some(end),
                    ..Default::default()
                },
            )
            .unwrap_or_else(|error| panic!("{stub:?}: {error}"));
        let coupons: Vec<(Date, f64)> = ended
            .get_flows()
            .iter()
            .filter(|flow| matches!(flow.get_kind(), CFKind::Fixed | CFKind::Stub))
            .map(|flow| (flow.get_date(), flow.get_amount().amount()))
            .collect();
        let expected = [
            (date!(2025 - 07 - 01), first),
            (date!(2026 - 01 - 01), 5.0),
            (end, 2.5),
        ];
        assert_eq!(coupons.len(), expected.len(), "{stub:?}: {coupons:?}");
        for ((on, amount), (expected_on, expected_amount)) in coupons.into_iter().zip(expected) {
            assert_eq!(on, expected_on, "{stub:?}");
            assert_close(amount, expected_amount);
        }
        assert_close(total(&ended, &[CFKind::Notional], end), 100.0);
    }
}

/// The fixed payment that leaves 100 after four half years, one at 5% and three at
/// 6%, is (105 x 1.06^3 - 100) / (1.06^3 + 1.06^2 + 1.06 + 1) = 5.7277. It repays
/// 0.7277 on 1 July and is 0.2286 short of the 5.9563 of interest on 1 January,
/// which the loan takes on. Worked at 40 digits outside the engine.
#[test]
fn an_early_end_repays_interest_that_was_added_to_the_loan() {
    let mut loan = semiannual_loan(CouponType::Cash);
    loan.maturity = date!(2027 - 01 - 01);
    loan.amortization = AmortizationSpec::LevelPayment {
        start: None,
        end: None,
        final_notional: Some(usd(100.0)),
        amortization_periods: None,
        reset_policy: LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
    };
    let end = date!(2026 - 04 - 01);
    let ended = loan
        .cashflow_schedule_with_adjustments(
            &MarketContext::new(),
            loan.issue_date,
            &LoanScheduleAdjustments {
                margin_steps: &[MarginStep {
                    date: date!(2025 - 07 - 01),
                    delta_bp: dec!(200),
                }],
                accelerated_maturity: Some(end),
                ..Default::default()
            },
        )
        .expect("ended loan");
    assert_close(
        capitalized(&ended, date!(2026 - 01 - 01)),
        0.228_591_492_373,
    );
    let repaid = total(&ended, &[CFKind::Amortization, CFKind::Notional], end);
    assert_close(repaid, 99.500_847_617_254);
}

/// A revolver pays the same interest and fees on the same dates before an early
/// end. Its first period starts in the middle of a quarter.
#[test]
fn an_early_end_does_not_move_the_payments_of_a_revolver() {
    let kinds = [CFKind::Fixed, CFKind::CommitmentFee, CFKind::UsageFee];
    let mut facility = revolver(Vec::new());
    facility.issue_date = date!(2025 - 02 - 15);
    facility.business_day_convention = BusinessDayConvention::Unadjusted;
    let end = date!(2025 - 08 - 15);
    let paid = |accelerated_maturity| -> Vec<(Date, CFKind, Money)> {
        facility
            .cashflow_schedule_with_adjustments(
                &MarketContext::new(),
                facility.issue_date,
                &LoanScheduleAdjustments {
                    accelerated_maturity,
                    ..Default::default()
                },
            )
            .expect("schedule")
            .get_flows()
            .iter()
            .filter(|flow| kinds.contains(&flow.get_kind()) && flow.get_date() < end)
            .map(|flow| (flow.get_date(), flow.get_kind(), flow.get_amount()))
            .collect()
    };
    let contractual = paid(None);
    let mut dates: Vec<Date> = contractual.iter().map(|row| row.0).collect();
    dates.dedup();
    assert_eq!(dates, [date!(2025 - 04 - 01), date!(2025 - 07 - 01)]);
    assert_eq!(paid(Some(end)), contractual);
}

/// A margin step after the early end was part of the rates that set a fixed level
/// payment, so the instalments before the end do not change.
#[test]
fn an_early_end_keeps_a_level_payment_sized_on_later_margin_steps() {
    use finstack_quant_valuations_fixed_income::revolving_credit::RevolverTermOutSpec;

    let level = AmortizationSpec::LevelPayment {
        start: None,
        end: None,
        final_notional: Some(usd(0.0)),
        amortization_periods: None,
        reset_policy: LevelPaymentResetPolicy::FixedPaymentCapZero,
    };
    let steps = [MarginStep {
        date: date!(2027 - 01 - 01),
        delta_bp: dec!(400),
    }];
    let mut loan = semiannual_loan(CouponType::Cash);
    loan.maturity = date!(2028 - 01 - 01);
    loan.amortization = level.clone();
    let mut facility = revolver(Vec::new());
    facility.maturity = date!(2028 - 01 - 01);
    facility.term_out = Some(RevolverTermOutSpec {
        conversion_date: date!(2025 - 07 - 01),
        amortization: level,
        term_out_fee_bp: dec!(0),
        term_out_margin_step_bp: dec!(0),
    });
    let end = date!(2026 - 08 - 15);
    let repaid = |on_loan: bool, accelerated_maturity, margin_steps| -> Vec<(Date, Money)> {
        let market = MarketContext::new();
        let adjustments = LoanScheduleAdjustments {
            margin_steps,
            accelerated_maturity,
            ..Default::default()
        };
        let schedule = if on_loan {
            loan.cashflow_schedule_with_adjustments(&market, loan.issue_date, &adjustments)
        } else {
            facility.cashflow_schedule_with_adjustments(&market, facility.issue_date, &adjustments)
        };
        schedule
            .expect("schedule")
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind() == CFKind::Amortization && flow.get_date() < end)
            .map(|flow| (flow.get_date(), flow.get_amount()))
            .collect()
    };
    for on_loan in [true, false] {
        let contractual = repaid(on_loan, None, &steps);
        assert!(contractual.len() >= 3, "{contractual:?}");
        assert_ne!(contractual, repaid(on_loan, None, &[]));
        assert_eq!(repaid(on_loan, Some(end), &steps), contractual);
    }
}

/// A custom index without a tenor is a deposit for the whole coupon. Ending the
/// loan inside the coupon does not change the rate that was fixed at its start.
#[test]
fn an_early_end_keeps_the_rate_fixed_for_the_whole_period() {
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};

    let issue = date!(2025 - 01 - 01);
    let curve = ForwardCurve::builder("CUSTOM-FIXED")
        .base_date(issue)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.5, 0.99),
            (0.8, 0.95),
            (1.0, 0.94),
            (2.0, 0.85),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new().insert(curve).expect("market");
    let rate = RateSpec::Floating(FloatingRateSpec {
        index_id: "CUSTOM-FIXED".into(),
        forward_curve_id: Some("CUSTOM-FIXED".into()),
        fixing_calendar_id: Some("weekends_only".into()),
        compounding: FloatingLegCompounding::Simple,
        overnight_basis: None,
        overnight_index_constraints: None,
        index_day_count: Some(DayCount::Thirty360),
        ..sofr_rate(dec!(100))
    });
    let mut loan = semiannual_loan(CouponType::Cash);
    loan.rate = rate.clone();
    let mut facility = revolver(Vec::new());
    facility.rate = rate;
    if let RateSpec::Floating(spec) = &mut facility.rate {
        spec.index_day_count = Some(DayCount::Act360);
    }
    facility.frequency = Tenor::semi_annual();
    let end = date!(2025 - 10 - 01);
    let last_rate = |on_loan: bool, accelerated_maturity| -> f64 {
        let adjustments = LoanScheduleAdjustments {
            accelerated_maturity,
            ..Default::default()
        };
        let schedule = if on_loan {
            loan.cashflow_schedule_with_adjustments(&market, issue, &adjustments)
        } else {
            facility.cashflow_schedule_with_adjustments(&market, issue, &adjustments)
        };
        schedule
            .expect("schedule")
            .get_flows()
            .iter()
            .rfind(|flow| flow.get_kind() == CFKind::Floating)
            .and_then(|flow| flow.get_rate())
            .expect("last coupon rate")
    };
    for on_loan in [true, false] {
        assert_close(last_rate(on_loan, Some(end)), last_rate(on_loan, None));
    }
}
