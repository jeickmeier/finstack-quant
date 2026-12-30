//! Integration tests for DSCR / target-coverage debt sculpting.

use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CouponType, FixedCouponSpec, FloatingRateSpec,
    OvernightIndexConstraintApplication, RateSpec, RollRule, ScheduleParams,
};
use finstack_quant_cashflows::sculpting::{
    CfadsAlignment, SculptedDebtResult, SculptingBindingConstraint, SculptingConstraints,
    SculptingRequest, TargetDscrSpec, sculpt_debt,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use rust_decimal::Decimal;
use time::Month;

fn d(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("valid date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("valid money")
}

fn annual_30360() -> ScheduleParams {
    ScheduleParams {
        frequency: Tenor::annual(),
        day_count: DayCount::Thirty360,
        business_day_convention: BusinessDayConvention::Unadjusted,
        calendar_id: "weekends_only".into(),
        stub: StubKind::None,
        end_of_month: false,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
        roll_rule: RollRule::None,
    }
}

#[test]
fn constant_and_stepped_dscr_reproduce_exact_target_coverage_in_cashflow_builder() {
    let issue = d(2025, Month::January, 1);
    let maturity = d(2029, Month::January, 1);
    let cfads = vec![
        (d(2026, Month::January, 1), usd(130.0)),
        (d(2027, Month::January, 1), usd(156.0)),
        (d(2028, Month::January, 1), usd(182.0)),
        (d(2029, Month::January, 1), usd(140.0)),
    ];

    // Stepped target DSCR: 1.30x contracted (Y1-Y3), 1.40x merchant (Y4)
    let req = SculptingRequest {
        issue_date: issue,
        maturity,
        currency: Currency::USD,
        cfads,
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Stepped {
            schedule: vec![
                (d(2025, Month::January, 1), 1.30),
                (d(2028, Month::January, 2), 1.40),
            ],
        },
        rate: RateSpec::Fixed { rate: 0.08 },
        schedule: annual_30360(),
        periodic_fee_bp: Decimal::ZERO,
        constraints: SculptingConstraints::default(),
        as_of: None,
    };

    let res = sculpt_debt(&req, None).expect("sculpted debt");
    assert_eq!(res.binding_constraint, SculptingBindingConstraint::Dscr);
    assert!((res.dscr_uplift_factor - 1.0).abs() < 1e-12);
    assert_eq!(res.periods.len(), 4);

    // Independently discounted debt services [100, 120, 140, 100] at 8%
    // annual effective. USD 1e-6 covers the solver's convergence budget.
    let expected_b0 = 380.1127500512756;
    assert!(
        (res.sized_principal.amount() - expected_b0).abs() < 1e-6,
        "expected {expected_b0:.6}, got {:.6}",
        res.sized_principal.amount()
    );

    for (period, target) in res.periods.iter().zip([1.30, 1.30, 1.30, 1.40]) {
        assert_eq!(period.target_dscr, target);
        let actual = period.actual_dscr.expect("positive ds");
        assert!(
            (actual - target).abs() < 1e-6,
            "on {}: expected {:.6}x, got {:.6}x",
            period.accrual_end,
            period.target_dscr,
            actual
        );
    }
    // Sized repayments keep 12 places; the last one is the remaining balance.
    for period in &res.periods[..3] {
        let repaid = period.scheduled_principal.amount_decimal();
        assert!(repaid.normalize().scale() <= 12, "{repaid}");
    }
    assert_eq!(
        res.periods[3].scheduled_principal,
        res.periods[3].opening_balance
    );
    assert!(res.periods[3].closing_balance.amount_decimal().is_zero());

    // Plugging the emitted AmortizationSpec back into CashFlowBuilder reproduces identical schedule
    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(res.sized_principal, issue, maturity)
        .amortization(res.amortization.clone())
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: Decimal::new(8, 2),
            schedule: annual_30360(),
        });
    let rebuilt = b.build(None, None).expect("rebuilt");
    assert_eq!(rebuilt.get_flows().len(), res.schedule.get_flows().len());
    assert_eq!(res.to_table().expect("table").get_row_count(), 4);
}

#[test]
fn dip_in_cfads_enforces_non_negative_principal_and_dscr_floor() {
    let issue = d(2025, Month::January, 1);
    let maturity = d(2028, Month::January, 1);
    // Period 2 has a severe CFADS dip (2.0) at 10% rate and 1.0x target DSCR
    let req = SculptingRequest {
        issue_date: issue,
        maturity,
        currency: Currency::USD,
        cfads: vec![
            (d(2026, Month::January, 1), usd(50.0)),
            (d(2027, Month::January, 1), usd(2.0)),
            (d(2028, Month::January, 1), usd(50.0)),
        ],
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.0 },
        rate: RateSpec::Fixed { rate: 0.10 },
        schedule: annual_30360(),
        periodic_fee_bp: Decimal::ZERO,
        constraints: SculptingConstraints {
            non_negative_principal: true,
            ..Default::default()
        },
        as_of: None,
    };

    let res = sculpt_debt(&req, None).expect("dip sculpted");
    // Analytical optimum: B_1 capped at 2 / 0.10 = 20, B_0 = (20 + 50) / 1.10 = 63.636363...
    assert!((res.sized_principal.amount() - 63.63636363636363).abs() < 1e-6);
    assert!(res.periods[1].scheduled_principal.amount().abs() < 1e-9);
    for p in &res.periods {
        assert!(p.scheduled_principal.amount() >= -1e-9);
        assert!(p.actual_dscr.expect("dscr") >= 1.0 - 1e-6);
    }

    // At the interest-only boundary, 17 × 10% rounds just above 1.70 in
    // binary arithmetic. The shortfall must not capitalize any interest.
    let mut boundary = req;
    boundary.cfads[0].1 = usd(1.70);
    let result = sculpt_debt(&boundary, None).expect("first period covers interest exactly");
    let first = &result.periods[0];
    assert_eq!(result.sized_principal, usd(17.0));
    assert_eq!(first.interest, usd(1.70));
    assert_eq!(first.capitalized_interest, usd(0.0));
    assert_eq!(first.scheduled_principal, usd(0.0));
    assert_eq!(first.closing_balance, usd(17.0));
    assert_eq!(first.actual_dscr, Some(1.0));
    assert_eq!(result.periods[2].closing_balance, usd(0.0));
}

#[test]
fn max_debt_and_llcr_caps_apply_uniform_dscr_uplift_with_balloon_and_grace() {
    let issue = d(2025, Month::January, 1);
    let maturity = d(2029, Month::January, 1);
    let req = SculptingRequest {
        issue_date: issue,
        maturity,
        currency: Currency::USD,
        cfads: vec![
            (d(2026, Month::January, 1), usd(100.0)),
            (d(2027, Month::January, 1), usd(150.0)),
            (d(2028, Month::January, 1), usd(150.0)),
            (d(2029, Month::January, 1), usd(150.0)),
        ],
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.25 },
        rate: RateSpec::Fixed { rate: 0.06 },
        schedule: annual_30360(),
        periodic_fee_bp: Decimal::ZERO,
        constraints: SculptingConstraints {
            grace_end: Some(d(2026, Month::January, 1)),
            target_balloon: Some(usd(50.0)),
            max_debt: Some(usd(250.0)),
            ..Default::default()
        },
        as_of: None,
    };

    let res = sculpt_debt(&req, None).expect("capped sculpted");
    assert_eq!(res.binding_constraint, SculptingBindingConstraint::MaxDebt);
    assert!((res.sized_principal.amount() - 250.0).abs() < 1e-6);
    assert!(res.dscr_uplift_factor > 1.0);
    // Period 1 is IO grace -> 0 scheduled principal
    assert!(res.periods[0].scheduled_principal.amount().abs() < 1e-9);
    // Closing balance after Y4 scheduled principal equals target balloon 50
    assert!((res.periods[3].closing_balance.amount() - 50.0).abs() < 1e-6);
    // Maturity balloon emitted as CFKind::Notional
    let mut maturity_notional = res
        .schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Notional && cf.get_date() == maturity);
    let balloon = maturity_notional.next().expect("maturity balloon");
    assert!((balloon.get_amount().amount() - 50.0).abs() < 1e-6);
    assert!(maturity_notional.next().is_none());
    assert!(res.min_dscr >= 1.25 - 1e-6);

    // Min LLCR cap test
    let mut llcr_req = req;
    llcr_req.constraints.max_debt = None;
    llcr_req.constraints.grace_end = None;
    llcr_req.constraints.target_balloon = None;
    llcr_req.constraints.min_llcr = Some(2.0);
    let llcr_res = sculpt_debt(&llcr_req, None).expect("llcr capped");
    assert_eq!(
        llcr_res.binding_constraint,
        SculptingBindingConstraint::MinLlcr
    );
    assert!((llcr_res.llcr.expect("llcr") - 2.0).abs() < 1e-6);
}

#[test]
fn floating_rate_and_aggregate_by_period_sculpting_exact() {
    let issue = d(2025, Month::January, 1);
    let maturity = d(2027, Month::January, 1);
    let fwd = ForwardCurve::builder("USD-SOFR-6M")
        .base_date(issue)
        .day_count(DayCount::Thirty360)
        .index_tenor(Tenor::semi_annual())
        .knots([
            (0.0, 1.0),
            (1.0, 0.9607894391523232),
            (2.0, 0.9139311852712282),
            // The last six-month SOFR deposit matures after the final coupon date.
            (2.5, 0.8913661439068313),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("fwd");
    let market = MarketContext::new().insert(fwd).expect("market");

    let req = SculptingRequest {
        issue_date: issue,
        maturity,
        currency: Currency::USD,
        // Quarterly CFADS aggregated into semiannual debt service periods
        cfads: vec![
            (d(2025, Month::April, 1), usd(30.0)),
            (d(2025, Month::July, 1), usd(35.0)),
            (d(2025, Month::October, 1), usd(30.0)),
            (d(2026, Month::January, 1), usd(35.0)),
            (d(2026, Month::April, 1), usd(40.0)),
            (d(2026, Month::July, 1), usd(40.0)),
            (d(2026, Month::October, 1), usd(40.0)),
            (d(2027, Month::January, 1), usd(40.0)),
        ],
        cfads_alignment: CfadsAlignment::AggregateByPeriod,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
        rate: RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-SOFR-6M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-6M"),
            spread_bp: Decimal::from(200),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: Some(Decimal::ZERO),
            index_cap_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
            reset_frequency: Tenor::semi_annual(),
            index_tenor: Some(Tenor::semi_annual()),
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: None,
            overnight_basis: None,
            index_day_count: None,
        }),
        schedule: ScheduleParams {
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "weekends_only".into(),
            stub: StubKind::ShortFront,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        },
        periodic_fee_bp: Decimal::from(25),
        constraints: SculptingConstraints::default(),
        as_of: Some(issue),
    };

    let res = sculpt_debt(&req, Some(&market)).expect("floating sculpted");
    assert_eq!(res.periods.len(), 4);
    assert!((res.periods[0].cfads.amount() - 65.0).abs() < 1e-6);
    assert!((res.periods[2].cfads.amount() - 80.0).abs() < 1e-6);
    // Independent deposit strip using the QuantLib SOFR spot calendar,
    // 30/360 log-linear factors and ACT/360 quotes. Discount semiannual
    // services at the reset plus 200 bp and the 25 bp annual fee.
    assert!((res.sized_principal.amount() - 205.22317561152659).abs() < 1e-9);
    for (p, expected_fee) in res.periods.iter().zip([
        0.25652896951440823,
        0.20206896286071657,
        0.14585913445800303,
        0.07424901413631223,
    ]) {
        assert!((p.fees.amount() - expected_fee).abs() < 1e-10);
        assert!(
            (p.actual_dscr.expect("dscr") - 1.30).abs() < 1e-5,
            "floating sculpted DSCR mismatch on {}: {:?}",
            p.accrual_end,
            p.actual_dscr
        );
    }

    // A semiannual coupon can pay two quarterly resets. The Jan 1 holiday
    // moves its first fixing to Jan 2 without moving the contractual accrual.
    let mut request = req;
    let RateSpec::Floating(rate) = &mut request.rate else {
        unreachable!()
    };
    rate.reset_frequency = Tenor::quarterly();
    request.as_of = Some(d(2025, Month::April, 2));
    let market = market.insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR-6M",
            vec![
                (d(2025, Month::January, 2), 0.10),
                (d(2025, Month::April, 1), 0.02),
            ],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("published resets"),
    );
    let seasoned = sculpt_debt(&request, Some(&market)).expect("quarterly resets");
    let first = &seasoned.periods[0];
    // 30/360 accrues one quarter at 10% + 200bp and one at 2% + 200bp.
    // Reprice the same debt services with two quarterly observations per
    // period and the first two fixings. USD 1e-10 allows rate rounding.
    assert_eq!(seasoned.periods.len(), 4);
    assert!((first.opening_balance.amount() - 203.07233842815182).abs() < 1e-9);
    let interest = 8.122893537126073;
    assert!((first.interest.amount() - interest).abs() < 1e-10);
    assert!(
        seasoned
            .periods
            .iter()
            .all(|p| (p.actual_dscr.unwrap() - 1.30).abs() < 1e-5)
    );

    // Defer both reset components of the same coupon. USD 100 accrues
    // USD 3 in the first quarter and USD 1 in the second.
    request.constraints.non_negative_principal = false;
    request.constraints.max_debt = Some(usd(100.0));
    request.periodic_fee_bp = Decimal::ZERO;
    request.cfads[0].1 = usd(0.0);
    request.cfads[1].1 = usd(0.0);
    let deferred = sculpt_debt(&request, Some(&market)).expect("capitalize both resets");
    let first = &deferred.periods[0];
    assert_eq!(first.interest, usd(0.0));
    assert_eq!(first.actual_dscr, None);
    assert!((first.capitalized_interest.amount() - 4.0).abs() < 1e-12);
    assert_eq!(first.opening_balance, usd(100.0));
    assert!((first.closing_balance.amount() - 104.0).abs() < 1e-12);
    assert_eq!(deferred.periods.last().unwrap().closing_balance, usd(0.0));
}

fn millions(amount: i64) -> Money {
    Money::from((amount * 1_000_000, Currency::USD))
}

/// An annual 30/360 loan from January 1, 2025 with one CFADS entry per year.
fn annual_request(cfads: &[Money], rate: f64, dscr: f64) -> SculptingRequest {
    let year_end = |year: i32| d(2025 + year, Month::January, 1);
    SculptingRequest {
        issue_date: year_end(0),
        maturity: year_end(cfads.len() as i32),
        currency: Currency::USD,
        cfads: (1..).map(year_end).zip(cfads.iter().copied()).collect(),
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Constant { dscr },
        rate: RateSpec::Fixed { rate },
        schedule: annual_30360(),
        periodic_fee_bp: Decimal::ZERO,
        constraints: SculptingConstraints::default(),
        as_of: None,
    }
}

fn assert_principal(result: &SculptedDebtResult, expected: &[f64]) {
    assert_eq!(result.periods.len(), expected.len());
    for (period, principal) in result.periods.iter().zip(expected) {
        assert!(
            (period.scheduled_principal.amount() - principal).abs() < 1e-6,
            "{}: {} expected {principal}",
            period.accrual_end,
            period.scheduled_principal
        );
    }
}

/// Interest on the USD 60m balloon is 3.6m a year. The last year has 6m of cash,
/// so no plan can cover better than 6 / 3.6 = 1.6667x there, or 1.2821 times the
/// 1.30x target. Year 1 and year 2 may then spend 20m / 1.6667 = 12m each. The
/// loan pays down to the balloon and stays there.
#[test]
fn a_debt_cap_pays_down_to_the_balloon_at_the_best_even_coverage() {
    let cfads = [20, 20, 18, 12, 6].map(millions);
    for (cap, principal) in [
        (74, [7_560_000.0, 6_440_000.0, 0.0, 0.0, 0.0]),
        (70, [7_800_000.0, 2_200_000.0, 0.0, 0.0, 0.0]),
        (60, [0.0; 5]),
    ] {
        let mut request = annual_request(&cfads, 0.06, 1.3);
        request.constraints.target_balloon = Some(millions(60));
        request.constraints.max_debt = Some(millions(cap));
        let result = sculpt_debt(&request, None).expect("the balloon is covered every year");
        assert_eq!(result.sized_principal, millions(cap));
        assert_eq!(
            result.binding_constraint,
            SculptingBindingConstraint::MaxDebt
        );
        assert_principal(&result, &principal);
        assert!((result.dscr_uplift_factor - 1.282_051_282_051_282).abs() < 1e-12);
        assert!((result.min_dscr - 1.666_666_666_666_667).abs() < 1e-9);
    }

    // A thin middle year is the limit here: 3 of cash on 2.5 of interest.
    let mut request = annual_request(&[100.0, 3.0, 100.0].map(usd), 0.05, 1.0);
    request.constraints.target_balloon = Some(usd(50.0));
    request.constraints.max_debt = Some(usd(100.0));
    let result = sculpt_debt(&request, None).expect("covered");
    assert_principal(&result, &[50.0, 0.0, 0.0]);
    assert!((result.dscr_uplift_factor - 1.2).abs() < 1e-12);
    assert!((result.min_dscr - 1.2).abs() < 1e-9);
}

/// Allowing capitalization cannot make a loan harder to size. USD 3 of cash pays
/// 5% on 60 in the interest-only year, whichever mode is selected.
#[test]
fn an_interest_only_year_limits_the_size_with_or_without_capitalization() {
    let mut request = annual_request(&[3.0, 60.0, 60.0].map(usd), 0.05, 1.0);
    request.constraints.grace_end = Some(request.cfads[0].0);
    for non_negative_principal in [true, false] {
        request.constraints.non_negative_principal = non_negative_principal;
        let result = sculpt_debt(&request, None).expect("interest is covered");
        assert!((result.sized_principal.amount() - 60.0).abs() < 1e-9);
        assert_principal(&result, &[0.0, 57.0, 3.0]);
        assert!(
            result
                .periods
                .iter()
                .all(|p| p.capitalized_interest == usd(0.0))
        );
    }
}

/// A zero-coupon balloon needs no cash while it is outstanding.
#[test]
fn a_zero_rate_balloon_needs_no_final_cash() {
    // 1.8m / 1.3 = 1,384,615.384615 repays everything above the balloon.
    let cfads = [Money::from((1_800_000_i64, Currency::USD)), millions(0)];
    let mut request = annual_request(&cfads, 0.0, 1.3);
    request.constraints.target_balloon = Some(millions(70));
    let result = sculpt_debt(&request, None).expect("the balloon is redeemed at maturity");
    assert!((result.sized_principal.amount() - 71_384_615.384_615_38).abs() < 1e-6);
    assert_principal(&result, &[1_384_615.384_615_384_6, 0.0]);
    assert_eq!(result.periods[1].closing_balance, millions(70));

    // At the size of the balloon itself nothing falls due before maturity.
    let mut request = annual_request(&[10.0, 10.0].map(usd), 0.0, 1.0);
    request.constraints.target_balloon = Some(usd(50.0));
    request.constraints.max_debt = Some(usd(50.0));
    let result = sculpt_debt(&request, None).expect("no debt service");
    assert_eq!(result.sized_principal, usd(50.0));
    assert_principal(&result, &[0.0, 0.0]);
    assert_eq!(result.dscr_uplift_factor, 1.0);
}

/// A loan repaid before a year without cash owes nothing in that year. A residual
/// of 0.000000008 used to accrue interest and report 0.0x coverage.
#[test]
fn a_loan_repaid_before_a_year_without_cash_keeps_its_coverage() {
    let request = annual_request(&[20, 38, 0, 20].map(millions), 0.05, 1.25);
    let result = sculpt_debt(&request, None).expect("two years repay the loan");
    // (38m / 1.25 / 1.05 + 20m / 1.25) / 1.05
    assert!((result.sized_principal.amount() - 42_811_791.383_219_95).abs() < 1e-6);
    assert_eq!(result.periods[1].closing_balance, millions(0));
    for idle in &result.periods[2..] {
        assert_eq!(idle.total_debt_service, millions(0));
        assert_eq!(idle.actual_dscr, None);
    }
    assert!((result.min_dscr - 1.25).abs() < 1e-9);
}

/// The last three years pay only the 1% fee and capitalize the 6% coupon, so the
/// year-one balance is 170 / 1.06^3. The rounded coupons cannot reach 170 to the
/// twelfth decimal place, and the fee absorbs none of that rounding.
#[test]
fn a_fee_does_not_stop_the_last_coupons_from_deferring_in_full() {
    let mut request = annual_request(&[usd(170.0), usd(2.21), usd(85.0), usd(85.0)], 0.06, 1.3);
    request.periodic_fee_bp = Decimal::from(100);
    request.constraints = SculptingConstraints {
        non_negative_principal: false,
        target_balloon: Some(usd(170.0)),
        max_debt: Some(usd(204.0)),
        ..SculptingConstraints::default()
    };
    let result = sculpt_debt(&request, None).expect("the fee is covered every year");
    assert_eq!(result.sized_principal, usd(204.0));
    assert!((result.dscr_uplift_factor - 1.191016).abs() < 1e-12);
    for (period, (closing, fee)) in result.periods.iter().zip([
        (142.7352781154913, 2.04),
        (151.29939480242078, 1.4273527811549132),
        (160.37735849056602, 1.5129939480242078),
        (170.0, 1.6037735849056605),
    ]) {
        assert!((period.closing_balance.amount() - closing).abs() < 1e-11);
        assert!((period.fees.amount() - fee).abs() < 1e-11);
    }
}
