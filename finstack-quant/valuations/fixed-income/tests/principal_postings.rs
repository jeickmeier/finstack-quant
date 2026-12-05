//! Term loans and revolvers recompile their contractual schedule from their
//! own terms after a principal change settled outside the schedule.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::{AmortizationSpec, CashFlowSchedule, CouponType, RateSpec};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_fixed_income::loan_terms::PrincipalPosting;
use finstack_quant_valuations_fixed_income::revolving_credit::{
    DrawRepayEvent, DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use finstack_quant_valuations_fixed_income::term_loan::TermLoan;
use rust_decimal_macros::dec;
use time::macros::date;

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("finite amount")
}

fn posting(effective_date: Date, delta: f64) -> PrincipalPosting {
    PrincipalPosting {
        effective_date,
        delta: usd(delta),
    }
}

fn total(schedule: &CashFlowSchedule, kinds: &[CFKind], on: Date) -> f64 {
    schedule
        .get_flows()
        .iter()
        .filter(|flow| kinds.contains(&flow.get_kind()) && flow.get_date() == on)
        .map(|flow| flow.get_amount().amount())
        .sum()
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
    loan.rate = RateSpec::Fixed { rate: 0.10 };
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
        .cashflow_schedule_with_postings(
            &market,
            date!(2025 - 01 - 01),
            &[posting(date!(2025 - 04 - 01), -40.0)],
            &[],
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
        .cashflow_schedule_with_postings(&market, date!(2025 - 01 - 01), &[], &[])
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
    let loan = semiannual_loan(CouponType::Split {
        cash_fraction: dec!(0.75),
        pik_fraction: dec!(0.25),
    });
    let rebuilt = loan
        .cashflow_schedule_with_postings(
            &MarketContext::new(),
            date!(2025 - 01 - 01),
            &[posting(date!(2025 - 04 - 01), -40.0)],
            &[],
        )
        .expect("rebuilt schedule");
    let capitalized = |on: Date| -> f64 {
        rebuilt
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind() == CFKind::Pik && flow.get_date() == on)
            .filter_map(|flow| flow.get_principal_delta())
            .map(|delta| delta.amount())
            .sum()
    };
    let july = date!(2025 - 07 - 01);
    assert_close(total(&rebuilt, &[CFKind::Fixed], july), 3.0);
    assert_close(capitalized(july), 1.0);
    // 61 earns 10% for the second half year: 3.05 in total.
    let january = date!(2026 - 01 - 01);
    let second = total(&rebuilt, &[CFKind::Fixed], january) + capitalized(january);
    assert_close(second, 3.05);
}

/// Later amortization and the maturity redemption are sized on what remains,
/// on an actual-day basis with the posting inside a coupon.
#[test]
fn later_term_loan_principal_is_sized_on_what_remains() {
    let mut loan = semiannual_loan(CouponType::Cash);
    loan.frequency = Tenor::quarterly();
    loan.day_count = DayCount::Act365F;
    loan.amortization = AmortizationSpec::PercentOfOriginalPerPeriod { pct: 0.30 };
    let effective = date!(2025 - 02 - 15);
    let rebuilt = loan
        .cashflow_schedule_with_postings(
            &MarketContext::new(),
            date!(2025 - 01 - 01),
            &[posting(effective, -50.0)],
            &[],
        )
        .expect("rebuilt schedule");

    // 45 days on 100 and 45 days on 50 in the first quarter.
    assert_close(
        total(&rebuilt, &[CFKind::Fixed], date!(2025 - 04 - 01)),
        0.10 * (100.0 * 45.0 + 50.0 * 45.0) / 365.0,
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
fn a_term_loan_rejects_postings_it_cannot_apply() {
    let loan = semiannual_loan(CouponType::Cash);
    let market = MarketContext::new();
    let rebuild = |posting: PrincipalPosting| {
        loan.cashflow_schedule_with_postings(&market, date!(2025 - 01 - 01), &[posting], &[])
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
    let mut loan = semiannual_loan(CouponType::Split {
        cash_fraction: rust_decimal::Decimal::new(5, 1),
        pik_fraction: rust_decimal::Decimal::new(5, 1),
    });
    loan.frequency = Tenor::quarterly();
    loan.amortization = AmortizationSpec::PercentOfOriginalPerPeriod { pct: 0.30 };
    let rebuilt = loan
        .cashflow_schedule_with_postings(
            &MarketContext::new(),
            date!(2025 - 01 - 01),
            &[posting(date!(2025 - 02 - 15), -50.0)],
            &[],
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
        loan.cashflow_schedule_with_postings(
            &market,
            date!(2025 - 01 - 01),
            &[posting(date!(2025 - 10 - 01), -amount)],
            &[],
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
    facility.rate = RateSpec::Fixed { rate: 0.08 };
    facility.day_count = DayCount::Act360;
    facility.frequency = Tenor::quarterly();
    facility.fees = RevolvingCreditFees::flat(50.0, 25.0, 0.0).expect("fees");
    facility.draw_repay_spec = DrawRepaySpec::Deterministic(events);
    facility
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
    assert_close(interest, 100.0 * 0.08 * 90.0 / 360.0);
    assert_close(commitment_fee, 100.0 * 0.005 * 90.0 / 360.0);
    assert_close(usage_fee, 100.0 * 0.0025 * 90.0 / 360.0);

    // 40 swept at the close of 14 February: 45 days at 100, then 45 at 60.
    let rebuilt = facility
        .cashflow_schedule_with_postings(&market, as_of, &[posting(date!(2025 - 02 - 15), -40.0)])
        .expect("rebuilt schedule");
    let (interest, commitment_fee, usage_fee) = quarter_rows(&rebuilt, first);
    assert_close(interest, 0.08 * (100.0 * 45.0 + 60.0 * 45.0) / 360.0);
    assert_close(
        commitment_fee,
        0.005 * (100.0 * 45.0 + 140.0 * 45.0) / 360.0,
    );
    assert_close(usage_fee, 0.0025 * (100.0 * 45.0 + 60.0 * 45.0) / 360.0);

    // Interest earned before the posting is a row of its own with its own
    // accrual dates, so accrued interest at a later date keeps it whole.
    let mut slices: Vec<_> = rebuilt
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Fixed && flow.get_date() == first)
        .map(|flow| {
            let accrual = flow.get_accrual().as_ref().expect("accrual dates");
            (
                accrual.get_start(),
                accrual.get_end(),
                flow.get_amount().amount(),
            )
        })
        .collect();
    slices.sort_by_key(|slice| slice.0);
    assert_eq!(slices.len(), 2, "{slices:?}");
    assert_eq!((slices[0].0, slices[0].1), (as_of, date!(2025 - 02 - 15)));
    assert_close(slices[0].2, 100.0 * 0.08 * 45.0 / 360.0);
    assert_eq!(slices[1].0, date!(2025 - 02 - 15));
    assert_close(slices[1].2, 60.0 * 0.08 * 45.0 / 360.0);
    let cutoff = date!(2025 - 03 - 02);
    let quoted = finstack_quant_cashflows::accrual::accrued_interest_amount(
        &rebuilt,
        cutoff,
        &Default::default(),
    )
    .expect("cash quote");
    assert_close(quoted.amount(), (slices[0].2 + slices[1].2) * 60.0 / 90.0);
    let earned = finstack_quant_valuations_core::instruments::Instrument::earned_cash_interest(
        &facility, &rebuilt, cutoff,
    )
    .expect("earned cash after sweep");
    assert_close(earned.amount(), 0.08 * (100.0 * 45.0 + 60.0 * 15.0) / 360.0);

    // The posting is a zero-cash principal row and 60 is repaid at maturity.
    let row = rebuilt
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::PrePayment)
        .expect("posting row");
    assert_eq!(row.get_amount(), usd(0.0));
    assert_eq!(row.get_principal_delta(), Some(usd(-40.0)));
    let terminal: f64 = rebuilt
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Notional)
        .map(|flow| flow.get_amount().amount())
        .sum();
    assert_close(terminal, 60.0);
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
        .cashflow_schedule_with_postings(
            &market,
            facility.issue_date,
            &[posting(date!(2025 - 04 - 01), -100.0)],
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
    assert_close(coupons[0].1, 100.0 * 0.08 * 90.0 / 360.0);
    assert_close(coupons[1].1, 80.0 * 0.08 * 92.0 / 360.0);
    assert_close(coupons[2].1, 80.0 * 0.08 * 92.0 / 360.0);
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
        .cashflow_schedule_with_postings(&market, as_of, &[posting(date!(2025 - 05 - 15), -70.0)])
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
            .cashflow_schedule_with_postings(&market, as_of, &[posting])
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
    loan.rate = RateSpec::Fixed { rate: 0.20 };
    let market = MarketContext::new();
    assert_eq!(
        loan.coupon_period_starts().expect("coupon grid"),
        vec![date!(2025 - 01 - 01), date!(2025 - 07 - 01)]
    );
    let split = CouponType::Split {
        cash_fraction: dec!(0.6),
        pik_fraction: dec!(0.4),
    };
    let rebuilt = loan
        .cashflow_schedule_with_postings(
            &market,
            loan.issue_date,
            &[],
            &[CouponElection {
                effective_date: date!(2025 - 07 - 01),
                coupon_type: split,
            }],
        )
        .expect("elected schedule");
    let capitalized = |on: Date| -> f64 {
        rebuilt
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind() == CFKind::Pik && flow.get_date() == on)
            .filter_map(|flow| flow.get_principal_delta())
            .map(|delta| delta.amount())
            .sum()
    };
    let july = date!(2025 - 07 - 01);
    let january = date!(2026 - 01 - 01);
    assert_close(total(&rebuilt, &[CFKind::Fixed], july), 10.0);
    assert_close(capitalized(july), 0.0);
    assert_close(total(&rebuilt, &[CFKind::Fixed], january), 6.0);
    assert_close(capitalized(january), 4.0);
    assert_close(total(&rebuilt, &[CFKind::Notional], january), 104.0);

    // An election takes effect only at the start of a coupon period.
    let error = loan
        .cashflow_schedule_with_postings(
            &market,
            loan.issue_date,
            &[],
            &[CouponElection {
                effective_date: date!(2025 - 05 - 15),
                coupon_type: split,
            }],
        )
        .expect_err("off-cycle election")
        .to_string();
    assert!(error.contains("does not start a coupon period"), "{error}");
}

#[test]
fn a_scheduled_sofr_revolver_earns_only_observations_through_the_reporting_date() {
    use finstack_quant_cashflows::builder::FloatingRateSpec;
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
    let mut spec = FloatingRateSpec::sofr(0.into());
    spec.reset_frequency = Tenor::monthly();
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
    assert_close(earned.amount(), 0.08 * (100.0 * 45.0 + 60.0 * 15.0) / 360.0);
}

#[test]
fn a_term_revolver_uses_the_benchmark_publication_calendar_at_reset_and_reporting() {
    use finstack_quant_cashflows::builder::{FloatingLegCompounding, FloatingRateSpec};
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
        forward_curve_id: "USD-SOFR-3M".into(),
        reset_lag_days: 0,
        reset_frequency: Tenor::quarterly(),
        index_tenor: Some(Tenor::quarterly()),
        fixing_calendar_id: Some("weekends_only".into()),
        compounding: Some(FloatingLegCompounding::Simple),
        overnight_basis: None,
        ..FloatingRateSpec::sofr(0.into())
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
    assert_close(coupon.get_amount().amount(), 100.0 * 0.04 * 92.0 / 360.0);
    assert_close(
        facility
            .earned_cash_interest(&schedule, as_of)
            .expect("earned")
            .amount(),
        100.0 * 0.04 * 4.0 / 360.0,
    );
    let index_history = market.get_series("FIXING:USD-SOFR-3M").expect("series");
    let path = CashflowEngine::new(&facility, Some(&market), as_of, Some(index_history))
        .expect("path engine")
        .generate_stochastic_path(ThreeFactorPathData {
            payment_dates: vec![facility.issue_date, facility.maturity],
            time_points: vec![0.0, 92.0 / 365.0],
            utilization_path: vec![0.5; 2],
            short_rate_path: vec![0.20; 2],
            credit_spread_path: vec![0.0; 2],
            stochastic_rates: true,
        })
        .expect("path uses the published fixing");
    let path_coupon = path.schedule.coupons().next().expect("path coupon");
    assert_eq!(path_coupon.get_reset_date(), Some(observed));
    assert_close(
        path_coupon.get_amount().amount(),
        coupon.get_amount().amount(),
    );
}
