//! Amortization of original issue discount and upfront fees.
//!
//! The amounts were computed at 40 digits with Python's `decimal`, outside this
//! repository's code: the present value of the remaining flows at the yield
//! of a loan funded at face, less the same at the yield of the loan funded net,
//! both on ACT/365F with the yields found by bisection. With several draws, each has
//! its own such pair; cash after a later draw is split in proportion to value at
//! the yield of the whole loan funded at face.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::{AmortizationSpec, FloatingRateSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::metrics::returns::YieldBasis;
use finstack_quant_valuations_fixed_income::loan_quotes::{
    OidSchedule, oid_eir_schedule_from_flows,
};
use finstack_quant_valuations_fixed_income::loan_terms::{DrawEvent, OidEirSpec, UpfrontFee};
use finstack_quant_valuations_fixed_income::term_loan::{
    CashSweepEvent, CommitmentFeeBase, DdtlSpec, OidPolicy, TermLoan, TermLoanCovenantEvents,
};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::macros::date;

const ISSUE: Date = date!(2025 - 01 - 01);

fn usd(amount: i64) -> Money {
    Money::from((amount, Currency::USD))
}

/// USD 10 million, 8% annual coupons on 30/360, 2% upfront fee, due 1 January
/// 2028.
fn loan() -> TermLoan {
    let mut loan = TermLoan::example().expect("term loan example");
    loan.notional_limit = usd(10_000_000);
    loan.issue_date = ISSUE;
    loan.maturity = date!(2028 - 01 - 01);
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(8, 2),
    };
    loan.frequency = Tenor::annual();
    loan.day_count = DayCount::Thirty360;
    loan.yield_basis = YieldBasis::Act365F;
    loan.business_day_convention = BusinessDayConvention::Unadjusted;
    loan.calendar_id = None;
    loan.amortization = AmortizationSpec::None;
    loan.upfront_fee = Some(UpfrontFee::Amount(usd(200_000)));
    loan.oid_eir = Some(OidEirSpec::upfront_only());
    loan
}

fn oid(loan: &TermLoan, market: &MarketContext, as_of: Date) -> OidSchedule {
    let schedule = loan
        .raw_cashflow_schedule(market, as_of)
        .expect("contractual schedule");
    loan.oid_schedule(&schedule).expect("discount amortization")
}

fn assert_unamortized(schedule: &OidSchedule, expected: &[(Date, f64)]) {
    for (date, balance) in expected {
        let actual = schedule.unamortized_before(*date).expect("balance");
        assert!(
            (actual.amount() - balance).abs() < 0.005,
            "{date}: {actual} against {balance}"
        );
    }
}

#[test]
fn an_upfront_fee_amortizes_at_the_effective_rate_and_by_days_between_coupons() {
    let schedule = oid(&loan(), &MarketContext::new(), ISSUE);
    assert_unamortized(
        &schedule,
        &[
            // Nothing is carried into the issue date; the fee is paid on it.
            (ISSUE, 0.0),
            (date!(2025 - 04 - 01), 184_925.092_543_62),
            (date!(2026 - 01 - 01), 138_862.875_315_81),
            (date!(2027 - 01 - 01), 72_353.562_084_47),
            (date!(2027 - 10 - 01), 18_237.062_224_03),
            (date!(2028 - 01 - 01), 0.0),
        ],
    );
    let first = schedule
        .roll(usd(0), ISSUE, date!(2025 - 04 - 01))
        .expect("first quarter");
    assert_eq!(first.paid, usd(200_000));

    let mut without_fees = loan();
    without_fees.oid_eir = Some(OidEirSpec::default());
    let mut without_discount = loan();
    without_discount.upfront_fee = None;
    for plain in [without_fees, without_discount] {
        let schedule = oid(&plain, &MarketContext::new(), ISSUE);
        let life = schedule
            .roll(usd(0), ISSUE, date!(2028 - 01 - 02))
            .expect("whole life");
        assert_eq!((life.paid, life.closing), (usd(0), usd(0)));
    }
}

/// A 50,000 fee at issue, then draws of 6 and 4 million, each 2% withheld, at
/// 10% due 1 January 2027. The fee waits for the first draw; each draw adds its
/// own discount on its date.
#[test]
fn a_delayed_draw_loan_adds_each_draws_discount_when_it_is_drawn() {
    let mut loan = loan();
    loan.maturity = date!(2027 - 01 - 01);
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(10, 2),
    };
    loan.upfront_fee = Some(UpfrontFee::Amount(usd(50_000)));
    let second_draw = date!(2025 - 10 - 01);
    let draw = |date, amount| DrawEvent { date, amount };
    loan.ddtl = Some(DdtlSpec {
        commitment: usd(10_000_000),
        availability_start: ISSUE,
        availability_end: date!(2025 - 12 - 31),
        draws: vec![
            draw(date!(2025 - 04 - 01), usd(6_000_000)),
            draw(second_draw, usd(4_000_000)),
        ],
        commitment_steps: Vec::new(),
        usage_fee_bp: Decimal::ZERO,
        commitment_fee_bp: Decimal::ZERO,
        fee_base: CommitmentFeeBase::Undrawn,
        oid_policy: Some(OidPolicy::WithheldBp(dec!(200))),
    });
    let schedule = oid(&loan, &MarketContext::new(), ISSUE);
    assert_unamortized(
        &schedule,
        &[
            (date!(2025 - 02 - 15), 50_000.0),
            (date!(2025 - 04 - 01), 50_000.0),
            (second_draw, 126_311.954_773_64),
            (date!(2026 - 01 - 01), 167_290.972_767_06),
            (date!(2027 - 01 - 01), 0.0),
        ],
    );
    let year = schedule
        .roll(usd(0), ISSUE, date!(2026 - 01 - 01))
        .expect("first year");
    assert_eq!(year.paid, usd(250_000));

    // A draw withheld in full has no net proceeds and so no effective rate: the
    // 6,050,000 is spread over the 640 days from the draw, 365 of them left.
    if let Some(ddtl) = &mut loan.ddtl {
        ddtl.draws.truncate(1);
        ddtl.oid_policy = Some(OidPolicy::WithheldBp(dec!(10_000)));
    }
    let unfunded = oid(&loan, &MarketContext::new(), ISSUE);
    assert_unamortized(&unfunded, &[(date!(2026 - 01 - 01), 3_450_390.625)]);

    // Never drawn, the fee has no principal to earn a yield on and is spread
    // evenly over the 730 days to maturity.
    if let Some(ddtl) = &mut loan.ddtl {
        ddtl.draws.clear();
    }
    let undrawn = oid(&loan, &MarketContext::new(), ISSUE);
    assert_unamortized(&undrawn, &[(date!(2026 - 01 - 01), 25_000.0)]);
}

/// USD 1 million at issue and 100 million nine years later, 2% withheld on each, due
/// after ten years. The late draw's discount does not amortize the 20,000 that
/// came first.
#[test]
fn a_late_draw_leaves_the_first_draws_discount_alone() {
    let mut loan = loan();
    loan.maturity = date!(2035 - 01 - 01);
    loan.notional_limit = usd(101_000_000);
    loan.upfront_fee = None;
    let late = date!(2034 - 01 - 01);
    loan.ddtl = Some(DdtlSpec {
        commitment: usd(101_000_000),
        availability_start: ISSUE,
        availability_end: late,
        draws: vec![
            DrawEvent {
                date: ISSUE,
                amount: usd(1_000_000),
            },
            DrawEvent {
                date: late,
                amount: usd(100_000_000),
            },
        ],
        commitment_steps: Vec::new(),
        usage_fee_bp: Decimal::ZERO,
        commitment_fee_bp: Decimal::ZERO,
        fee_base: CommitmentFeeBase::Undrawn,
        oid_policy: Some(OidPolicy::WithheldBp(dec!(200))),
    });
    assert_unamortized(
        &oid(&loan, &MarketContext::new(), ISSUE),
        &[
            (date!(2026 - 01 - 01), 18_640.625_652_85),
            (date!(2030 - 01 - 01), 11_970.856_852_72),
            (late, 2_789.626_119_42),
            (date!(2035 - 01 - 01), 0.0),
        ],
    );
}

/// Issued on 1 January 2025 and valued in June 2027: 400 bp over an index that
/// fixed at 4%, then 6% twice. Past coupons come from the fixings, and the rise in
/// the index is no part of the amortization.
#[test]
fn a_floating_loan_issued_before_the_valuation_date_uses_its_fixings() {
    let as_of = date!(2027 - 06 - 01);
    let mut loan = loan();
    loan.day_count = DayCount::Act360;
    loan.rate = RateSpec::Floating(FloatingRateSpec {
        index_id: "USD-TERM".into(),
        forward_curve_id: Some("USD-TERM".into()),
        spread_bp: dec!(400),
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: None,
        reset_lag_days: 0,
        fixing_calendar_id: Some("weekends_only".into()),
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: Some(DayCount::Act360),
    });
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-TERM",
        vec![
            (ISSUE, 0.04),
            (date!(2026 - 01 - 01), 0.06),
            (date!(2027 - 01 - 01), 0.06),
        ],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let market = MarketContext::new()
        .insert(ForwardCurve::flat("USD-TERM", as_of, 0.06, DayCount::Act360).expect("forward"))
        .expect("market")
        .insert_series(fixings);
    assert_unamortized(
        &oid(&loan, &market, as_of),
        &[
            (date!(2026 - 01 - 01), 140_202.619_265_85),
            (date!(2027 - 01 - 01), 73_268.976_719_41),
            (date!(2028 - 01 - 01), 0.0),
        ],
    );
}

/// A 5 million cash sweep on 1 January 2026 is cash the lender receives: the
/// effective rate of the 2% fee is 9.16% over the shorter average life, against
/// 8.79% without the sweep.
#[test]
fn the_effective_rate_counts_a_cash_sweep_as_cash_received() {
    let mut loan = loan();
    loan.covenants = Some(TermLoanCovenantEvents {
        cash_sweeps: vec![CashSweepEvent {
            date: date!(2026 - 01 - 01),
            amount: usd(5_000_000),
        }],
        ..TermLoanCovenantEvents::default()
    });
    let schedule = loan
        .raw_cashflow_schedule(&MarketContext::new(), ISSUE)
        .expect("contractual schedule");
    let eir = oid_eir_schedule_from_flows(
        &schedule,
        &[],
        None,
        loan.yield_basis,
        loan.currency,
        &OidEirSpec::upfront_only(),
        finstack_quant_valuations_fixed_income::loan_quotes::DEFAULT_EIR_TERMINAL_TOLERANCE,
    )
    .expect("effective rate");
    assert!((eir.effective_rate - 0.091_627_797_913_229).abs() < 1e-10);
}

#[test]
fn ddtl_commitment_fee_splits_across_off_grid_repayment() {
    let mut loan = loan();
    loan.maturity = date!(2026 - 01 - 01);
    loan.rate = RateSpec::Fixed { rate: dec!(0.05) };
    loan.upfront_fee = None;
    loan.ddtl = Some(DdtlSpec {
        commitment: usd(10_000_000),
        availability_start: ISSUE,
        availability_end: date!(2026 - 01 - 01),
        draws: vec![DrawEvent {
            date: ISSUE,
            amount: usd(10_000_000),
        }],
        commitment_steps: Vec::new(),
        usage_fee_bp: Decimal::ZERO,
        commitment_fee_bp: dec!(100),
        fee_base: CommitmentFeeBase::CommitmentMinusOutstanding,
        oid_policy: None,
    });
    // Mid-year off-grid sweep of 5,000,000 frees 5,000,000 undrawn for H2.
    loan.covenants = Some(TermLoanCovenantEvents {
        cash_sweeps: vec![CashSweepEvent {
            date: date!(2025 - 07 - 01),
            amount: usd(5_000_000),
        }],
        ..TermLoanCovenantEvents::default()
    });
    let schedule = loan
        .raw_cashflow_schedule(&MarketContext::new(), ISSUE)
        .expect("schedule");
    let fee_total: f64 = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == finstack_quant_core::cashflow::CFKind::CommitmentFee)
        .map(|cf| cf.get_amount().amount())
        .sum();
    // H1 (180/360) undrawn=0 -> $0; H2 (180/360) undrawn=5,000,000 @ 100 bp -> $25,000.
    assert!(
        (fee_total - 25_000.0).abs() < 1.0,
        "off-grid sweep must accrue H2 commitment fee on freed undrawn, got {fee_total}"
    );
}
